//! 通知 1 件の中身と、Windows に渡す XML。

use crate::{Error, Result};
use std::{
    fmt::{self, Display, Write as _},
    path::{Path, PathBuf},
    time::Duration,
};

/// ボタン・入力欄・選択肢の、それぞれの上限。
///
/// 超えると Windows は成功を返しながら、題名も本文もない通知を出す。
const MAX_ITEMS: usize = 5;

/// アプリが受け取るボタンの `activationType`。
const FOREGROUND: &str = "foreground";

/// 通知 1 件の内容。
///
/// 出すまでは何も起きない。[`Notifier::show`](crate::Notifier::show) に渡して出す。
#[derive(Clone, Debug, Default, PartialEq)]
#[must_use = "Notifier::show に渡すまで表示されません"]
pub struct Toast {
    raw: Option<String>,
    title: String,
    body: String,
    source: String,
    action: String,
    images: Vec<(&'static str, PathBuf)>,
    progress: Option<Progress>,
    inputs: Vec<Input>,
    buttons: Vec<Button>,
    sound: Sound,
    scenario: Option<Scenario>,
    long: bool,
    pub(crate) tag: Option<String>,
    pub(crate) quiet: bool,
    pub(crate) expires_in: Option<Duration>,
}

impl Toast {
    /// 題名だけの通知。
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    /// [トーストの XML](https://learn.microsoft.com/windows/apps/develop/notifications/app-notifications/app-notifications-schema)
    /// をそのまま使う。このクレートにない見た目にしたいときの逃げ道。
    ///
    /// 見た目を決めるほかのメソッドは効かなくなる。[`tag`](Self::tag)・[`quiet`](Self::quiet)・
    /// [`expires_in`](Self::expires_in) は効く。中身の検査もしないので、ボタンが多すぎるなどの間違いは、
    /// 題名も本文もない通知になって現れる。
    pub fn from_xml(xml: impl Into<String>) -> Self {
        Self {
            raw: Some(xml.into()),
            ..Self::default()
        }
    }

    /// 題名の下の文。改行できる。
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = body.into();
        self
    }

    /// 一番下に小さく出す出どころ（「メール経由」など）。
    pub fn source(mut self, source: impl Into<String>) -> Self {
        self.source = source.into();
        self
    }

    /// 通知の本体（ボタン以外）が押されたときに届く [`Click::action`](crate::Click::action)。
    pub fn on_click(mut self, action: impl Into<String>) -> Self {
        self.action = action.into();
        self
    }

    /// 通知の名前（64 文字まで）。
    ///
    /// 同じ名前の通知を出すと前のものと置き換わる。[`Notifier::update`](crate::Notifier::update) と
    /// [`Notifier::remove`](crate::Notifier::remove) も、この名前で通知を指す。
    pub fn tag(mut self, tag: impl Into<String>) -> Self {
        self.tag = Some(tag.into());
        self
    }

    /// 題名の左に出す画像。付けないと、登録した送り主のアイコンだけになる。
    ///
    /// 通知の画像に使えるのは、手元のファイルだけ。どれも絶対パスで指定する。
    pub fn logo(self, path: impl AsRef<Path>) -> Self {
        self.with_image(r#" placement="appLogoOverride""#, path)
    }

    /// [`logo`](Self::logo) を丸く切り抜いて出す。人の顔などに。
    pub fn round_logo(self, path: impl AsRef<Path>) -> Self {
        self.with_image(r#" placement="appLogoOverride" hint-crop="circle""#, path)
    }

    /// 通知の一番上に、幅いっぱいに出す画像。
    pub fn hero(self, path: impl AsRef<Path>) -> Self {
        self.with_image(r#" placement="hero""#, path)
    }

    /// 文の下に出す画像。
    pub fn image(self, path: impl AsRef<Path>) -> Self {
        self.with_image("", path)
    }

    fn with_image(mut self, attributes: &'static str, path: impl AsRef<Path>) -> Self {
        self.images.push((attributes, path.as_ref().to_owned()));
        self
    }

    /// 進捗バー。出した後は [`Notifier::update`](crate::Notifier::update) で進める。
    /// そのためには [`tag`](Self::tag) も要る。
    pub fn progress(mut self, progress: Progress) -> Self {
        self.progress = Some(progress);
        self
    }

    /// 入力欄を足す。5 個まで。
    pub fn input(mut self, input: Input) -> Self {
        self.inputs.push(input);
        self
    }

    /// ボタンを足す。5 個まで。
    pub fn button(mut self, button: Button) -> Self {
        self.buttons.push(button);
        self
    }

    /// 出すときの音。付けないと、通知のふつうの音が鳴る。
    pub fn sound(mut self, sound: Sound) -> Self {
        self.sound = sound;
        self
    }

    /// 通知の種類。画面に残り続けるものなど、ふるまいが変わる。
    pub fn scenario(mut self, scenario: Scenario) -> Self {
        self.scenario = Some(scenario);
        self
    }

    /// ポップアップを約 25 秒出す。付けないときは約 7 秒。
    pub fn long(mut self) -> Self {
        self.long = true;
        self
    }

    /// ポップアップを出さず、通知センターに入れるだけにする。
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    /// この時間が過ぎたら、通知センターからも消す。最長は 3 日で、付けないときも 3 日で消える。
    pub fn expires_in(mut self, duration: Duration) -> Self {
        self.expires_in = Some(duration);
        self
    }

    /// Windows に渡す XML。
    pub fn to_xml(&self) -> String {
        self.raw.clone().unwrap_or_else(|| {
            let mut xml = String::new();
            self.write_xml(&mut xml)
                .expect("String への書き込みは失敗しない");
            xml
        })
    }

    fn write_xml(&self, xml: &mut String) -> fmt::Result {
        write!(xml, r#"<toast launch="{}""#, Esc(&self.action))?;
        if self.long {
            xml.push_str(r#" duration="long""#);
        }
        if let Some(scenario) = self.scenario {
            write!(xml, r#" scenario="{}""#, scenario.name())?;
        }
        if self.buttons.iter().any(|button| button.style.is_some()) {
            xml.push_str(r#" useButtonStyle="true""#);
        }
        xml.push_str(r#"><visual><binding template="ToastGeneric">"#);
        write!(xml, "<text>{}</text>", Esc(&self.title))?;
        if !self.body.is_empty() {
            write!(xml, "<text>{}</text>", Esc(&self.body))?;
        }
        if !self.source.is_empty() {
            write!(
                xml,
                r#"<text placement="attribution">{}</text>"#,
                Esc(&self.source)
            )?;
        }
        for (attributes, path) in &self.images {
            write!(
                xml,
                r#"<image src="{}"{attributes}/>"#,
                Esc(&file_url(path))
            )?;
        }
        if self.progress.is_some() {
            xml.push_str(Progress::XML);
        }
        xml.push_str("</binding></visual>");
        if let Some(attributes) = self.sound.attributes() {
            write!(xml, "<audio {attributes}/>")?;
        }
        if !self.inputs.is_empty() || !self.buttons.is_empty() {
            xml.push_str("<actions>");
            for input in &self.inputs {
                input.write_xml(xml)?;
            }
            for button in &self.buttons {
                button.write_xml(xml)?;
            }
            xml.push_str("</actions>");
        }
        xml.push_str("</toast>");
        Ok(())
    }

    /// XML の `{…}` に入れる、後から書き換えられる値。
    pub(crate) fn data(&self) -> Option<[(&'static str, String); 4]> {
        self.progress.as_ref().map(Progress::data)
    }

    /// Windows が自分で済ませるボタン（開く・閉じる）の `action`。アプリに届けるものではない。
    ///
    /// 同じ文字列をアプリ向けにも使っているときは、どちらが押されたか分からないので含めない（届ける）。
    pub(crate) fn handled_by_windows(&self) -> Vec<String> {
        let for_app = |action: &String| {
            *action == self.action
                || self
                    .buttons
                    .iter()
                    .any(|button| button.activation == FOREGROUND && button.action == *action)
        };
        self.buttons
            .iter()
            .filter(|button| button.activation != FOREGROUND && !for_app(&button.action))
            .map(|button| button.action.clone())
            .collect()
    }

    /// Windows が中身を出さずに済ませてしまう組み立てを、出す前に弾く。
    pub(crate) fn check(&self) -> Result<()> {
        let reason = if self.buttons.len() > MAX_ITEMS {
            "ボタンは 5 個までです"
        } else if self
            .tag
            .as_ref()
            .is_some_and(|tag| !(1..=64).contains(&tag.encode_utf16().count()))
        {
            "tag は 1〜64 文字にしてください"
        } else if self.inputs.len() > MAX_ITEMS {
            "入力欄は 5 個までです"
        } else if self
            .inputs
            .iter()
            .any(|input| input.options.len() > MAX_ITEMS)
        {
            "選択肢は 5 個までです"
        } else {
            let mut paths = self.images.iter().map(|(_, path)| path);
            return match paths.find(|path| !path.is_absolute()) {
                Some(path) => Err(Error::RelativePath(path.clone())),
                None => Ok(()),
            };
        };
        Err(Error::InvalidToast(reason))
    }
}

/// 通知のボタン。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Button {
    label: String,
    action: String,
    activation: &'static str,
    style: Option<&'static str>,
    input: Option<String>,
}

impl Button {
    /// 押すと、ハンドラに [`Click::action`](crate::Click::action) として `action` が届くボタン。
    ///
    /// アプリの終了後や、ほかの通知が出ているときに押されることもある。どの通知の何かが分かる文字列にする
    /// （`"reply:42"` など）。
    pub fn new(label: impl Into<String>, action: impl Into<String>) -> Self {
        Self::with_activation(label, action, FOREGROUND)
    }

    /// 押すと `url` を既定のアプリで開くボタン。ハンドラには何も届かない。
    pub fn open(label: impl Into<String>, url: impl Into<String>) -> Self {
        Self::with_activation(label, url, "protocol")
    }

    /// 通知を閉じるだけのボタン。ハンドラには何も届かない。
    pub fn dismiss(label: impl Into<String>) -> Self {
        Self::with_activation(label, "dismiss", "system")
    }

    fn with_activation(
        label: impl Into<String>,
        action: impl Into<String>,
        activation: &'static str,
    ) -> Self {
        Self {
            label: label.into(),
            action: action.into(),
            activation,
            style: None,
            input: None,
        }
    }

    /// 緑のボタンにする（Windows 11）。
    pub fn positive(mut self) -> Self {
        self.style = Some("Success");
        self
    }

    /// 赤いボタンにする（Windows 11）。
    pub fn critical(mut self) -> Self {
        self.style = Some("Critical");
        self
    }

    /// 下に並べず、入力欄 `input` の右隣に置く。
    pub fn beside(mut self, input: impl Into<String>) -> Self {
        self.input = Some(input.into());
        self
    }

    fn write_xml(&self, xml: &mut String) -> fmt::Result {
        write!(
            xml,
            r#"<action content="{}" arguments="{}" activationType="{}""#,
            Esc(&self.label),
            Esc(&self.action),
            self.activation
        )?;
        if let Some(style) = self.style {
            write!(xml, r#" hint-buttonStyle="{style}""#)?;
        }
        if let Some(input) = &self.input {
            write!(xml, r#" hint-inputId="{}""#, Esc(input))?;
        }
        xml.push_str("/>");
        Ok(())
    }
}

/// 通知の入力欄。中身は、ボタンか本体が押されたときに [`Click::inputs`](crate::Click::inputs) で届く。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    id: String,
    title: String,
    placeholder: String,
    options: Vec<(String, String)>,
}

impl Input {
    /// 文字の入力欄。`placeholder` は、空のときに薄く出す案内。
    pub fn text(id: impl Into<String>, placeholder: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: String::new(),
            placeholder: placeholder.into(),
            options: Vec::new(),
        }
    }

    /// 一覧から 1 つ選ぶ欄。`options` は（届く値, 表示する文）の並びで、5 個まで。最初のものを選んだ状態で出す。
    pub fn select<V: Into<String>, L: Into<String>>(
        id: impl Into<String>,
        options: impl IntoIterator<Item = (V, L)>,
    ) -> Self {
        Self {
            id: id.into(),
            title: String::new(),
            placeholder: String::new(),
            options: options
                .into_iter()
                .map(|(value, label)| (value.into(), label.into()))
                .collect(),
        }
    }

    /// 欄の上に出す見出し。
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    fn write_xml(&self, xml: &mut String) -> fmt::Result {
        write!(xml, r#"<input id="{}""#, Esc(&self.id))?;
        if !self.title.is_empty() {
            write!(xml, r#" title="{}""#, Esc(&self.title))?;
        }
        let Some((first, _)) = self.options.first() else {
            let placeholder = Esc(&self.placeholder);
            return write!(xml, r#" type="text" placeHolderContent="{placeholder}"/>"#);
        };
        write!(xml, r#" type="selection" defaultInput="{}">"#, Esc(first))?;
        for (value, label) in &self.options {
            write!(
                xml,
                r#"<selection id="{}" content="{}"/>"#,
                Esc(value),
                Esc(label)
            )?;
        }
        xml.push_str("</input>");
        Ok(())
    }
}

/// 通知の中の進捗バー。
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    title: String,
    value: Option<f64>,
    label: Option<String>,
    status: String,
}

impl Progress {
    /// 値を直接書くと後から動かせないので、`{…}` にして [`data`](Self::data) の値を差し込む。
    const XML: &'static str = r#"<progress title="{title}" value="{value}" valueStringOverride="{label}" status="{status}"/>"#;

    /// `status` はバーの左下に出す文（「ダウンロード中」など）。値を決めるまでは、動き続けるバーになる。
    pub fn new(status: impl Into<String>) -> Self {
        Self {
            title: String::new(),
            value: None,
            label: None,
            status: status.into(),
        }
    }

    /// バーの上に出す題名（ファイル名など）。
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// 進み具合（0.0〜1.0）。
    pub fn value(mut self, value: f64) -> Self {
        self.value = value.is_finite().then(|| value.clamp(0.0, 1.0));
        self
    }

    /// バーの右下に出す文。付けないと「70%」のような割合になる。
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub(crate) fn data(&self) -> [(&'static str, String); 4] {
        let percent = || self.value.map(|value| format!("{:.0}%", value * 100.0));
        let value = self.value.map(|value| value.to_string());
        [
            ("title", self.title.clone()),
            ("value", value.unwrap_or_else(|| "indeterminate".into())),
            (
                "label",
                self.label.clone().or_else(percent).unwrap_or_default(),
            ),
            ("status", self.status.clone()),
        ]
    }
}

/// 通知の音。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Sound {
    /// 通知のふつうの音。
    #[default]
    Default,
    /// メッセージの着信音。
    Message,
    /// メールの着信音。
    Mail,
    /// 予定の音。
    Reminder,
    /// SMS の着信音。
    Sms,
    /// 鳴らさない。
    Silent,
}

impl Sound {
    fn attributes(self) -> Option<&'static str> {
        Some(match self {
            Self::Default => return None,
            Self::Message => r#"src="ms-winsoundevent:Notification.IM""#,
            Self::Mail => r#"src="ms-winsoundevent:Notification.Mail""#,
            Self::Reminder => r#"src="ms-winsoundevent:Notification.Reminder""#,
            Self::Sms => r#"src="ms-winsoundevent:Notification.SMS""#,
            Self::Silent => r#"silent="true""#,
        })
    }
}

/// 通知の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Scenario {
    /// 閉じるまで画面に残す。ボタンが 1 つもないと、ふつうの通知になる（[`Button::dismiss`] でもよい）。
    Reminder,
    /// [`Reminder`](Self::Reminder) に加えて、アラームの音を繰り返す。
    Alarm,
    /// 着信の画面の形で、閉じるまで残す。
    IncomingCall,
    /// 応答不可の間も出せる、重要な通知（Windows 11）。それを許すかどうかは利用者が選ぶ。
    Urgent,
}

impl Scenario {
    fn name(self) -> &'static str {
        match self {
            Self::Reminder => "reminder",
            Self::Alarm => "alarm",
            Self::IncomingCall => "incomingCall",
            Self::Urgent => "urgent",
        }
    }
}

/// XML に埋め込む文字列。
///
/// 改行とタブは、属性の中でも空白に変わらないように番号で書く。XML に書けない文字は、
/// 1 つでも混ざると通知ごと失敗するので捨てる。
struct Esc<'a>(&'a str);

impl Display for Esc<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for c in self.0.chars() {
            match c {
                '&' => f.write_str("&amp;")?,
                '<' => f.write_str("&lt;")?,
                '>' => f.write_str("&gt;")?,
                '"' => f.write_str("&quot;")?,
                '\n' | '\r' | '\t' => write!(f, "&#{};", u32::from(c))?,
                '\0'..='\x1f' | '\u{fffe}' | '\u{ffff}' => {}
                c => f.write_char(c)?,
            }
        }
        Ok(())
    }
}

/// 画像の絶対パスを `file:` の URL にする。
fn file_url(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    // `fs::canonicalize` などが付ける `\\?\` は URL に書けない。
    let path = match path.strip_prefix("//?/UNC/") {
        Some(share) => format!("//{share}"),
        None => path.strip_prefix("//?/").unwrap_or(&path).to_owned(),
    };
    let path = path.replace('%', "%25").replace('#', "%23");
    let root = if path.starts_with("//") {
        "file:"
    } else {
        "file:///"
    };
    format!("{root}{path}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::{
        Data::Xml::Dom::XmlDocument, UI::Notifications::ToastNotification, core::HSTRING,
    };

    /// XML として正しいかは、自分の思い込みではなく Windows に読ませて確かめる。
    fn windows_accepts(toast: &Toast) {
        let xml = toast.to_xml();
        let document = XmlDocument::new().unwrap();
        document
            .LoadXml(&HSTRING::from(&xml))
            .unwrap_or_else(|error| panic!("{error}: {xml}"));
        ToastNotification::CreateToastNotification(&document).unwrap();
    }

    #[test]
    fn a_plain_toast_is_just_a_title() {
        let toast = Toast::new("題名");
        assert_eq!(
            toast.to_xml(),
            r#"<toast launch=""><visual><binding template="ToastGeneric"><text>題名</text></binding></visual></toast>"#
        );
        windows_accepts(&toast);
    }

    #[test]
    fn every_part_ends_up_in_the_xml() {
        let toast = Toast::new("題名")
            .body("本文")
            .source("メール経由")
            .on_click("open")
            .round_logo(r"C:\a\顔.png")
            .hero(r"C:\a\hero.png")
            .image(r"C:\a\b.png")
            .progress(Progress::new("転送中"))
            .input(Input::text("reply", "返信を入力").title("返信"))
            .input(Input::select("when", [("5", "5分後"), ("15", "15分後")]))
            .button(Button::new("送信", "send").positive().beside("reply"))
            .button(Button::open("開く", "https://example.com/?a=1&b=2"))
            .button(Button::dismiss("閉じる").critical())
            .sound(Sound::Mail)
            .scenario(Scenario::Reminder)
            .long();
        let expected = [
            r#"<toast launch="open" duration="long" scenario="reminder" useButtonStyle="true">"#,
            r#"<visual><binding template="ToastGeneric">"#,
            r#"<text>題名</text><text>本文</text><text placement="attribution">メール経由</text>"#,
            r#"<image src="file:///C:/a/顔.png" placement="appLogoOverride" hint-crop="circle"/>"#,
            r#"<image src="file:///C:/a/hero.png" placement="hero"/>"#,
            r#"<image src="file:///C:/a/b.png"/>"#,
            Progress::XML,
            r#"</binding></visual><audio src="ms-winsoundevent:Notification.Mail"/><actions>"#,
            r#"<input id="reply" title="返信" type="text" placeHolderContent="返信を入力"/>"#,
            r#"<input id="when" type="selection" defaultInput="5">"#,
            r#"<selection id="5" content="5分後"/><selection id="15" content="15分後"/></input>"#,
            r#"<action content="送信" arguments="send" activationType="foreground" hint-buttonStyle="Success" hint-inputId="reply"/>"#,
            r#"<action content="開く" arguments="https://example.com/?a=1&amp;b=2" activationType="protocol"/>"#,
            r#"<action content="閉じる" arguments="dismiss" activationType="system" hint-buttonStyle="Critical"/>"#,
            r#"</actions></toast>"#,
        ]
        .concat();
        assert_eq!(toast.to_xml(), expected);
        windows_accepts(&toast);
    }

    #[test]
    fn hostile_text_cannot_break_the_xml() {
        let hostile = "<\"&'>\0\x01\x1f\u{fffe}\u{7f}\r\n\t{x}]]><!--🎧";
        let toast = Toast::new(hostile)
            .body(hostile)
            .source(hostile)
            .on_click(hostile)
            .image(hostile)
            .input(Input::text(hostile, hostile).title(hostile))
            .input(Input::select(hostile, [(hostile, hostile)]))
            .button(Button::new(hostile, hostile).beside(hostile));
        windows_accepts(&toast);
        assert!(toast.to_xml().contains("&#13;&#10;&#9;{x}"));
    }

    #[test]
    fn too_many_items_are_rejected() {
        let buttons = |n| (0..n).fold(Toast::new("題名"), |t, _| t.button(Button::new("a", "a")));
        assert!(buttons(5).check().is_ok());
        assert!(buttons(6).check().is_err());

        let inputs = |n| (0..n).fold(Toast::new("題名"), |t, _| t.input(Input::text("a", "a")));
        assert!(inputs(5).check().is_ok());
        assert!(inputs(6).check().is_err());

        let options = |n| Toast::new("題名").input(Input::select("a", vec![("a", "a"); n]));
        assert!(options(5).check().is_ok());
        assert!(options(6).check().is_err());
    }

    #[test]
    fn tags_have_a_length_limit() {
        let tag = |tag: &str| Toast::new("題名").tag(tag).check().is_ok();
        assert!(tag("a") && tag(&"あ".repeat(64)));
        assert!(!tag("") && !tag(&"あ".repeat(65)));
    }

    #[test]
    fn images_need_absolute_paths() {
        let image = |path: &str| Toast::new("題名").logo(r"C:\a.png").image(path).check();
        assert!(image(r"C:\b.png").is_ok());
        assert!(image(r"\\server\share\b.png").is_ok());
        for relative in ["b.png", r".\b.png", r"\b.png", "C:b.png"] {
            assert!(
                matches!(image(relative), Err(Error::RelativePath(path)) if path == Path::new(relative)),
                "{relative} を通してしまう"
            );
        }
    }

    #[test]
    fn knows_which_buttons_windows_handles() {
        let toast = Toast::new("題名")
            .button(Button::new("送信", "send"))
            .button(Button::open("開く", "https://example.com/"))
            .button(Button::dismiss("閉じる"));
        assert_eq!(
            toast.handled_by_windows(),
            ["https://example.com/", "dismiss"]
        );
        let toast = toast.button(Button::new("やめる", "dismiss"));
        assert_eq!(toast.handled_by_windows(), ["https://example.com/"]);
        let toast = toast.on_click("https://example.com/");
        assert!(toast.handled_by_windows().is_empty());
    }

    #[test]
    fn raw_xml_is_passed_through() {
        let xml = "<toast><visual><binding template='ToastGeneric'><text>a</text></binding></visual></toast>";
        let toast = Toast::from_xml(xml).body("使われない").tag("名前");
        assert_eq!(toast.to_xml(), xml);
        assert_eq!(toast.tag.as_deref(), Some("名前"));
    }

    #[test]
    fn progress_fills_in_what_is_missing() {
        let values = |progress: Progress| progress.data().map(|(_, value)| value);
        assert_eq!(
            values(Progress::new("準備中")),
            ["", "indeterminate", "", "準備中"]
        );
        assert_eq!(
            values(Progress::new("転送中").value(0.7)),
            ["", "0.7", "70%", "転送中"]
        );
        assert_eq!(
            values(Progress::new("転送中").value(7.0)),
            ["", "1", "100%", "転送中"]
        );
        assert_eq!(
            values(Progress::new("転送中").value(f64::NAN)),
            ["", "indeterminate", "", "転送中"]
        );
        assert_eq!(
            values(
                Progress::new("転送中")
                    .title("a.mp4")
                    .value(0.5)
                    .label("5/10 MB")
            ),
            ["a.mp4", "0.5", "5/10 MB", "転送中"]
        );
    }

    #[test]
    fn paths_become_file_urls() {
        let url = |path: &str| file_url(Path::new(path));
        assert_eq!(url(r"C:\a b\絵.png"), "file:///C:/a b/絵.png");
        assert_eq!(url(r"C:\50%#1.png"), "file:///C:/50%25%231.png");
        assert_eq!(url(r"\\?\C:\a.png"), "file:///C:/a.png");
        assert_eq!(url(r"\\server\share\a.png"), "file://server/share/a.png");
        assert_eq!(
            url(r"\\?\UNC\server\share\a.png"),
            "file://server/share/a.png"
        );
    }
}
