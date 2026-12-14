use crate::{
    Click, CloseReason, Error, Event, Progress, Result, Toast,
    activator::ClickServer,
    app_id::AppId,
    event::{Handler, dispatch},
    registry,
};
use std::{
    fmt,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use windows::{
    Data::Xml::Dom::XmlDocument,
    Foundation::{
        Collections::StringMap, DateTime, IPropertyValue, IReference, PropertyValue,
        TypedEventHandler,
    },
    UI::Notifications::{
        NotificationData, NotificationSetting, NotificationUpdateResult, ToastActivatedEventArgs,
        ToastDismissalReason, ToastDismissedEventArgs, ToastFailedEventArgs, ToastNotification,
        ToastNotificationManager, ToastNotifier,
    },
    Win32::Foundation::ERROR_NOT_FOUND,
    core::{HRESULT, HSTRING, IInspectable, Interface, Ref},
};

/// 名前を付けた通知を入れるグループ。
///
/// パッケージ化していないアプリは、グループなしの通知を名前だけで消すことができないので、いつも同じものを付ける。
const GROUP: &str = "oshirase";

/// 登録した送り主。通知を出す窓口。
///
/// アプリが動いている間は持っておく。捨てると、[`launch_on_click`](NotifierBuilder::launch_on_click) の
/// クリックがこのプロセスに届かなくなり、Windows が exe をもう 1 つ起動する。
///
/// どのスレッドからでも使える。COM の初期化もメッセージループも要らない。
pub struct Notifier {
    app_id: HSTRING,
    inner: ToastNotifier,
    handler: Handler,
    /// 終了後のクリックにも備えるときだけある。クリックはすべてこちらに届く。
    server: Option<ClickServer>,
}

/// [`Notifier`] の作りかけ。[`Notifier::builder`] で作る。
#[must_use = "register を呼ぶまで登録されません"]
pub struct NotifierBuilder {
    app_id: String,
    name: String,
    icon: Option<PathBuf>,
    launch_on_click: bool,
    handler: Handler,
}

impl Notifier {
    /// 送り主の登録を始める。
    ///
    /// - `app_id`: 送り主の ID（AUMID）。`"会社や作者.アプリ"` の形で、ほかのアプリと重ならないもの。
    ///   128 文字まで。出した後で変えると、Windows からは別のアプリに見える
    /// - `name`: 通知の上と、Windows の設定の「通知」に出る名前
    pub fn builder(app_id: impl Into<String>, name: impl Into<String>) -> NotifierBuilder {
        NotifierBuilder {
            app_id: app_id.into(),
            name: name.into(),
            icon: None,
            launch_on_click: false,
            handler: Arc::new(|_| {}),
        }
    }

    /// 通知を出す。
    ///
    /// 利用者が通知を切っているときも `Ok` になる（何も出ない）。知りたいときは [`is_enabled`](Self::is_enabled)。
    pub fn show(&self, toast: &Toast) -> Result<()> {
        toast.check()?;
        self.show_checked(toast).map_err(Error::windows)
    }

    fn show_checked(&self, toast: &Toast) -> windows::core::Result<()> {
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(toast.to_xml()))?;
        let notification = ToastNotification::CreateToastNotification(&document)?;
        if let Some(tag) = &toast.tag {
            notification.SetTag(&HSTRING::from(tag))?;
            notification.SetGroup(&HSTRING::from(GROUP))?;
        }
        if let Some(values) = toast.data() {
            notification.SetData(&notification_data(&values)?)?;
        }
        if let Some(duration) = toast.expires_in {
            notification.SetExpirationTime(&time_after(duration)?)?;
        }
        notification.SetSuppressPopup(toast.quiet)?;
        self.subscribe(&notification, toast)?;
        self.inner.Show(&notification)
    }

    fn subscribe(
        &self,
        notification: &ToastNotification,
        toast: &Toast,
    ) -> windows::core::Result<()> {
        // COM のサーバーがあるときは、同じクリックがこちらにも届く。二重にならないよう、どちらか一方だけを使う。
        if self.server.is_none() {
            let (handler, ignored) = (self.handler.clone(), toast.handled_by_windows());
            notification.Activated(&TypedEventHandler::new(
                move |_, args: Ref<IInspectable>| {
                    let click = click(args.ok()?.cast()?)?;
                    // COM の側には、Windows が自分で済ませるボタンのクリックは届かない。それに合わせる。
                    if !ignored.contains(&click.action) {
                        dispatch(&handler, Event::Clicked(click));
                    }
                    Ok(())
                },
            ))?;
        }

        let tag = toast.tag.clone();
        let (handler, closed_tag) = (self.handler.clone(), tag.clone());
        notification.Dismissed(&TypedEventHandler::new(
            move |_, args: Ref<ToastDismissedEventArgs>| {
                let reason = match args.ok()?.Reason()? {
                    ToastDismissalReason::UserCanceled => CloseReason::Dismissed,
                    ToastDismissalReason::ApplicationHidden => CloseReason::Removed,
                    _ => CloseReason::TimedOut,
                };
                dispatch(
                    &handler,
                    Event::Closed {
                        tag: closed_tag.clone(),
                        reason,
                    },
                );
                Ok(())
            },
        ))?;

        let handler = self.handler.clone();
        notification.Failed(&TypedEventHandler::new(
            move |_, args: Ref<ToastFailedEventArgs>| {
                let code = args.ok()?.ErrorCode()?.0;
                dispatch(
                    &handler,
                    Event::Failed {
                        tag: tag.clone(),
                        code,
                    },
                );
                Ok(())
            },
        ))?;
        Ok(())
    }

    /// `tag` の通知の進捗バーを、通知を出し直さずに書き換える。
    ///
    /// 通知がもうないとき（利用者が消したなど）は `false`。
    pub fn update(&self, tag: &str, progress: &Progress) -> Result<bool> {
        let update = || {
            let data = notification_data(&progress.data())?;
            self.inner
                .UpdateWithTagAndGroup(&data, &HSTRING::from(tag), &HSTRING::from(GROUP))
        };
        update()
            .map(|result| result == NotificationUpdateResult::Succeeded)
            .map_err(Error::windows)
    }

    /// `tag` の通知を、画面と通知センターから消す。なければ何もしない。
    pub fn remove(&self, tag: &str) -> Result<()> {
        let remove = || {
            let history = ToastNotificationManager::History()?;
            history.RemoveGroupedTagWithId(&HSTRING::from(tag), &HSTRING::from(GROUP), &self.app_id)
        };
        ignore_not_found(remove()).map_err(Error::windows)
    }

    /// このアプリの通知をすべて、画面と通知センターから消す。
    pub fn clear(&self) -> Result<()> {
        clear(&self.app_id).map_err(Error::windows)
    }

    /// このアプリの通知が、Windows の設定で許可されているか。応答不可モードかどうかは関係しない。
    pub fn is_enabled(&self) -> Result<bool> {
        match self.inner.Setting() {
            Ok(setting) => Ok(setting == NotificationSetting::Enabled),
            // 最初の 1 件を出すまでは設定がまだない。切られているわけではない。
            Err(error) if is_not_found(&error) => Ok(true),
            Err(error) => Err(Error::windows(error)),
        }
    }

    /// 登録を消す。アンインストールするときに呼ぶ。
    ///
    /// 通知センターに残っている通知と、Windows の設定の「通知」の項目も一緒に消える。
    pub fn unregister(app_id: &str) -> Result<()> {
        let app_id = AppId::new(app_id)?;
        let unregister = || {
            // 登録を消した後では、通知を消せない。
            clear(&HSTRING::from(app_id.as_str()))?;
            registry::delete(&app_id.key())?;
            registry::delete(&app_id.class_key())?;
            registry::delete(&app_id.settings_key())
        };
        unregister().map_err(Error::windows)
    }
}

impl fmt::Debug for Notifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Notifier")
            .field("app_id", &self.app_id)
            .field("launch_on_click", &self.server.is_some())
            .finish_non_exhaustive()
    }
}

impl NotifierBuilder {
    /// 通知の上に出るアイコン（PNG か ICO）。付けないと、Windows の既定のアイコンになる。
    ///
    /// 絶対パスで指定する。通知を出すたびに読まれるので、消えない場所に置く。ほぼ一色の画像だと、
    /// Windows が色を反転して出すことがある。
    pub fn icon(mut self, path: impl AsRef<Path>) -> Self {
        self.icon = Some(path.as_ref().to_owned());
        self
    }

    /// 通知に起きたことを受け取る。
    ///
    /// Windows のスレッドから呼ばれる。GUI の状態には触らず、チャンネルで送って自分のスレッドで処理する。
    pub fn on_event(mut self, handler: impl Fn(Event) + Send + Sync + 'static) -> Self {
        self.handler = Arc::new(handler);
        self
    }

    /// アプリの終了後に通知が押されたときも、Windows にこの exe を起動させて受け取る。
    ///
    /// 起動された後に [`register`](Self::register) を呼ぶと、押されたクリックがハンドラに届く。
    /// クリックで起動されたのかは [`launched_by_click`] で分かる。
    ///
    /// - exe の場所を登録するので、アプリを移したら、一度起動し直すまで終了後のクリックは届かない
    /// - 起動されたときのカレントフォルダは `System32` になる。ファイルは、exe の場所などから絶対パスで探す
    /// - 起動されたときは、引数に `-Embedding` が付く
    pub fn launch_on_click(mut self) -> Self {
        self.launch_on_click = true;
        self
    }

    /// 送り主を Windows に登録する。アプリを起動するたびに呼ぶ。
    ///
    /// 登録先は `HKEY_CURRENT_USER` で、管理者の権限は要らない。前と同じ内容なら何も変わらない。
    /// 同じ ID を複数の exe で使うと、最後に登録した exe の内容になる。
    pub fn register(mut self) -> Result<Notifier> {
        let app_id = AppId::new(self.app_id)?;
        if let Some(icon) = self.icon.take_if(|icon| !icon.is_absolute()) {
            return Err(Error::RelativePath(icon));
        }
        let exe = if self.launch_on_click {
            Some(std::env::current_exe().map_err(Error::Exe)?)
        } else {
            None
        };
        let icon = self.icon.as_deref();
        register(&app_id, &self.name, icon, exe.as_deref()).map_err(Error::windows)?;

        let server = exe
            .map(|_| ClickServer::start(app_id.class_id(), self.handler.clone()))
            .transpose()
            .map_err(Error::windows)?;
        let id = HSTRING::from(app_id.as_str());
        let inner =
            ToastNotificationManager::CreateToastNotifierWithId(&id).map_err(Error::windows)?;
        Ok(Notifier {
            app_id: id,
            inner,
            handler: self.handler,
            server,
        })
    }
}

/// クリックで起動されたプロセスか。
///
/// [`NotifierBuilder::launch_on_click`] のクリックで Windows が起動した exe では `true`。
/// ウィンドウを出さずに用事だけ済ませて終わる、といった使い分けに使う。
pub fn launched_by_click() -> bool {
    // COM がサーバーを起動するときに、必ず付ける引数。
    std::env::args_os().any(|arg| arg == "-Embedding")
}

/// レジストリに送り主を書く。使わない項目は、前の版が書いたものが残らないように消す。
fn register(
    app_id: &AppId,
    name: &str,
    icon: Option<&Path>,
    exe: Option<&Path>,
) -> windows::core::Result<()> {
    let key = app_id.key();
    registry::set(&key, "DisplayName", Some(name))?;
    registry::set(&key, "IconUri", icon.map(Path::to_string_lossy).as_deref())?;
    let Some(exe) = exe else {
        registry::set(&key, "CustomActivator", None)?;
        return registry::delete(&app_id.class_key());
    };
    registry::set(&key, "CustomActivator", Some(&app_id.class_id_string()))?;
    let command = format!("\"{}\"", exe.display());
    registry::set(
        &format!(r"{}\LocalServer32", app_id.class_key()),
        "",
        Some(&command),
    )
}

fn click(args: ToastActivatedEventArgs) -> windows::core::Result<Click> {
    // 入力欄を受け取れない古い Windows でも、どのボタンかだけは届ける。
    let inputs = args.UserInput().map(|inputs| {
        let text = |value: IInspectable| value.cast::<IPropertyValue>()?.GetString();
        inputs
            .into_iter()
            .filter_map(|input| {
                Some((
                    input.Key().ok()?.to_string_lossy(),
                    text(input.Value().ok()?).ok()?.to_string_lossy(),
                ))
            })
            .collect()
    });
    Ok(Click {
        action: args.Arguments()?.to_string_lossy(),
        inputs: inputs.unwrap_or_default(),
    })
}

fn notification_data(values: &[(&str, String)]) -> windows::core::Result<NotificationData> {
    let map = StringMap::new()?;
    for (key, value) in values {
        map.Insert(&HSTRING::from(*key), &HSTRING::from(value))?;
    }
    // 仕様では番号が一番大きいものが表示され、0 ならいつでも表示される。起動し直したアプリは前の番号を知らないので、0 にする。
    NotificationData::CreateNotificationDataWithValuesAndSequenceNumber(&map, 0)
}

/// 今から `duration` 後の時刻。
fn time_after(duration: Duration) -> windows::core::Result<IReference<DateTime>> {
    let since_unix_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    PropertyValue::CreateDateTime(date_time(since_unix_epoch.saturating_add(duration)))?.cast()
}

/// Windows の時刻は、1601 年からの 100 ナノ秒単位の数。
fn date_time(since_unix_epoch: Duration) -> DateTime {
    const UNIX_EPOCH_IN_WINDOWS: Duration = Duration::from_secs(11_644_473_600);
    let ticks = since_unix_epoch
        .saturating_add(UNIX_EPOCH_IN_WINDOWS)
        .as_nanos()
        / 100;
    DateTime {
        UniversalTime: i64::try_from(ticks).unwrap_or(i64::MAX),
    }
}

fn clear(app_id: &HSTRING) -> windows::core::Result<()> {
    ignore_not_found(ToastNotificationManager::History()?.ClearWithId(app_id))
}

/// 一度も通知を出していない送り主や、もうない通知を消そうとしたときは、消えているのと同じこと。
fn ignore_not_found(result: windows::core::Result<()>) -> windows::core::Result<()> {
    match result {
        Err(error) if is_not_found(&error) => Ok(()),
        result => result,
    }
}

fn is_not_found(error: &windows::core::Error) -> bool {
    error.code() == HRESULT::from_win32(ERROR_NOT_FOUND.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn can_be_shared_between_threads() {
        fn check<T: Send + Sync>() {}
        check::<Notifier>();
        check::<Event>();
        check::<Error>();
    }

    #[test]
    fn registers_and_cleans_up() {
        let app_id = AppId::new(format!("oshirase.Test.{}", std::process::id())).unwrap();
        let read = |name| registry::get(&app_id.key(), name);
        let server = format!(r"{}\LocalServer32", app_id.class_key());

        let (icon, exe) = (Path::new(r"C:\a b\絵.png"), Path::new(r"C:\a b\アプリ.exe"));
        register(&app_id, "テスト", Some(icon), Some(exe)).unwrap();
        assert_eq!(read("DisplayName").as_deref(), Some("テスト"));
        assert_eq!(read("IconUri").as_deref(), Some(r"C:\a b\絵.png"));
        assert_eq!(read("CustomActivator"), Some(app_id.class_id_string()));
        assert_eq!(
            registry::get(&server, "").as_deref(),
            Some(r#""C:\a b\アプリ.exe""#)
        );

        // 使うのをやめた項目が残ると、終了後のクリックで古い exe が起動する。
        register(&app_id, "テスト 2", None, None).unwrap();
        assert_eq!(read("DisplayName").as_deref(), Some("テスト 2"));
        assert_eq!(read("IconUri"), None);
        assert_eq!(read("CustomActivator"), None);
        assert_eq!(registry::get(&server, ""), None);

        registry::delete(&app_id.key()).unwrap();
        assert_eq!(read("DisplayName"), None);
    }

    #[test]
    fn refuses_bad_input_before_touching_the_registry() {
        let relative = Notifier::builder("oshirase.Test.Relative", "テスト").icon("icon.png");
        assert!(matches!(relative.register(), Err(Error::RelativePath(_))));
        let key = AppId::new("oshirase.Test.Relative").unwrap().key();
        assert_eq!(registry::get(&key, "DisplayName"), None);

        let bad_id = Notifier::builder(r"oshirase\Test", "テスト");
        assert!(matches!(bad_id.register(), Err(Error::InvalidAppId(_))));
    }

    #[test]
    fn converts_time() {
        assert_eq!(
            date_time(Duration::ZERO).UniversalTime,
            116_444_736_000_000_000
        );
        assert_eq!(date_time(Duration::MAX).UniversalTime, i64::MAX);
    }

    #[test]
    fn a_test_process_was_not_launched_by_a_click() {
        assert!(!launched_by_click());
    }
}
