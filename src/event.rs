use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

/// 通知に起きたこと。
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Event {
    /// 通知の本体かボタンが押された。
    Clicked(Click),
    /// ポップアップが消えた。
    Closed {
        /// [`Toast::tag`](crate::Toast::tag) で付けた名前。
        tag: Option<String>,
        /// 消えた理由。
        reason: CloseReason,
    },
    /// Windows が表示できなかった。
    Failed {
        /// [`Toast::tag`](crate::Toast::tag) で付けた名前。
        tag: Option<String>,
        /// HRESULT。
        code: i32,
    },
}

/// 押されたものと、そのときの入力欄の中身。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Click {
    /// [`Button::new`](crate::Button::new) か [`Toast::on_click`](crate::Toast::on_click) で付けた文字列。
    /// 本体が押されて `on_click` を付けていないときは空。
    pub action: String,
    /// 入力欄の ID と中身。
    pub inputs: Vec<(String, String)>,
}

impl Click {
    /// 入力欄 `id` の中身。
    pub fn input(&self, id: &str) -> Option<&str> {
        self.inputs
            .iter()
            .find(|(key, _)| key == id)
            .map(|(_, value)| value.as_str())
    }
}

/// ポップアップが消えた理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CloseReason {
    /// 時間が来て引っ込んだ。通知センターには残っていて、この後も押される。
    /// [`Toast::quiet`](crate::Toast::quiet) の通知では、出してすぐに届く。
    TimedOut,
    /// 利用者が閉じた。
    Dismissed,
    /// アプリが消した。
    Removed,
}

pub(crate) type Handler = Arc<dyn Fn(Event) + Send + Sync>;

/// ハンドラを呼ぶ。
///
/// 呼び出し元は Windows なので、panic をそのまま外へ出すとアプリごと落ちる。別スレッドの panic と同じ扱いにとどめる
/// （内容は panic フックが標準エラーに出す）。
pub(crate) fn dispatch(handler: &Handler, event: Event) {
    let _ = catch_unwind(AssertUnwindSafe(|| handler(event)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_an_input_by_id() {
        let click = Click {
            action: "send".into(),
            inputs: vec![
                ("reply".into(), "了解です".into()),
                ("when".into(), "5".into()),
            ],
        };
        assert_eq!(click.input("reply"), Some("了解です"));
        assert_eq!(click.input("none"), None);
    }

    #[test]
    fn a_panicking_handler_does_not_escape() {
        let handler: Handler = Arc::new(|_| panic!("ハンドラの中の panic（テスト用）"));
        dispatch(&handler, Event::Clicked(Click::default()));
    }
}
