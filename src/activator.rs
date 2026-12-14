//! 通知のクリックを受け取る COM サーバー（トーストのアクティベータ）。
//!
//! アプリが動いていればこのプロセスに、終了していれば Windows が exe を起動した後のプロセスに届く。

use crate::event::{Click, Event, Handler, dispatch};
use std::{ffi::c_void, thread};
use windows::{
    Win32::{
        Foundation::CLASS_E_NOAGGREGATION,
        System::Com::{
            CLSCTX_LOCAL_SERVER, CoIncrementMTAUsage, CoRegisterClassObject, CoRevokeClassObject,
            IClassFactory, IClassFactory_Impl, REGCLS_MULTIPLEUSE,
        },
        UI::Notifications::{
            INotificationActivationCallback, INotificationActivationCallback_Impl,
            NOTIFICATION_USER_INPUT_DATA,
        },
    },
    core::{BOOL, GUID, IUnknown, Interface, PCWSTR, Ref, Result, implement},
};

/// 受け付けている間だけ持っておく。捨てると受け付けをやめる。
pub(crate) struct ClickServer {
    cookie: u32,
}

impl ClickServer {
    pub(crate) fn start(class_id: GUID, handler: Handler) -> Result<Self> {
        // 誰も使っていないと MTA は片付けられ、登録ごと消える。プロセスが終わるまで残しておく。
        unsafe { CoIncrementMTAUsage()? };
        let cookie = on_mta(move || {
            let factory: IClassFactory = Factory(handler).into();
            unsafe {
                CoRegisterClassObject(&class_id, &factory, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE)
            }
        })?;
        Ok(Self { cookie })
    }
}

impl Drop for ClickServer {
    fn drop(&mut self) {
        let cookie = self.cookie;
        let _ = on_mta(move || unsafe { CoRevokeClassObject(cookie) });
    }
}

/// COM の登録と解除を MTA で行う。
///
/// GUI のスレッド（STA）で登録すると、メッセージループが止まっている間のクリックが届かない。
/// COM を初期化していない新しいスレッドは MTA に入るので、呼び出し元がどこでも登録先がそろう。
fn on_mta<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    thread::spawn(work)
        .join()
        .expect("COM の登録をするスレッドが panic した")
}

#[implement(INotificationActivationCallback)]
struct Activator(Handler);

impl INotificationActivationCallback_Impl for Activator_Impl {
    fn Activate(
        &self,
        _app_id: &PCWSTR,
        action: &PCWSTR,
        inputs: *const NOTIFICATION_USER_INPUT_DATA,
        count: u32,
    ) -> Result<()> {
        let text = |text: PCWSTR| {
            if text.is_null() {
                String::new()
            } else {
                String::from_utf16_lossy(unsafe { text.as_wide() })
            }
        };
        let inputs = if inputs.is_null() {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(inputs, count as usize) }
        };
        let click = Click {
            action: text(*action),
            inputs: inputs
                .iter()
                .map(|input| (text(input.Key), text(input.Value)))
                .collect(),
        };
        dispatch(&self.0, Event::Clicked(click));
        Ok(())
    }
}

/// `CoRegisterClassObject` が受け取るのは、アクティベータそのものではなく、それを作るファクトリー。
#[implement(IClassFactory)]
struct Factory(Handler);

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        interface: *const GUID,
        object: *mut *mut c_void,
    ) -> Result<()> {
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let activator: INotificationActivationCallback = Activator(self.0.clone()).into();
        unsafe { activator.query(interface, object).ok() }
    }

    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, mpsc};
    use windows::{Win32::System::Com::CoCreateInstance, core::w};

    /// Windows がクリックを届けるときと同じ手順で、自分自身を呼ぶ。
    fn activate(class_id: &GUID) -> Result<()> {
        let activator: INotificationActivationCallback =
            unsafe { CoCreateInstance(class_id, None, CLSCTX_LOCAL_SERVER)? };
        let inputs = [NOTIFICATION_USER_INPUT_DATA {
            Key: w!("reply"),
            Value: w!("了解です"),
        }];
        unsafe { activator.Activate(w!("test"), w!("send"), &inputs) }
    }

    #[test]
    fn delivers_clicks_until_it_is_dropped() {
        let class_id = GUID::from_u128(0x5f3f0c0e_8a1d_4f63_9d0f_0d2b7c1e6a01);
        let (sender, receiver) = mpsc::channel();
        let server =
            ClickServer::start(class_id, Arc::new(move |event| sender.send(event).unwrap()))
                .unwrap();

        activate(&class_id).unwrap();
        let Event::Clicked(click) = receiver.recv().unwrap() else {
            panic!("クリック以外が届いた");
        };
        assert_eq!(click.action, "send");
        assert_eq!(click.input("reply"), Some("了解です"));

        drop(server);
        assert!(activate(&class_id).is_err());
    }

    #[test]
    fn survives_a_panicking_handler() {
        let class_id = GUID::from_u128(0x5f3f0c0e_8a1d_4f63_9d0f_0d2b7c1e6a02);
        let _server = ClickServer::start(
            class_id,
            Arc::new(|_| panic!("ハンドラの中の panic（テスト用）")),
        )
        .unwrap();
        activate(&class_id).unwrap();
        activate(&class_id).unwrap();
    }
}
