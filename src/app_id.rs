use crate::{Error, Result};
use windows::core::GUID;

/// 通知の送り主の ID（AUMID）。
///
/// レジストリのキーの名前になり、登録を消すときはそのキーを丸ごと消す。空文字や `\` を通すと
/// ほかのアプリの登録まで巻き込むので、確かめた文字列しか持てないようにする。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AppId(String);

impl AppId {
    pub(crate) fn new(id: impl Into<String>) -> Result<Self> {
        let id = id.into();
        if id.is_empty() {
            return Err(Error::InvalidAppId("空です"));
        }
        if id.encode_utf16().count() > 128 {
            return Err(Error::InvalidAppId("128 文字を超えています"));
        }
        if id.contains(|c: char| c == '\\' || c.is_whitespace() || c.is_control()) {
            return Err(Error::InvalidAppId("空白・制御文字・\\ は使えません"));
        }
        Ok(Self(id))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// 送り主の名前とアイコンを登録するキー。
    pub(crate) fn key(&self) -> String {
        format!(r"Software\Classes\AppUserModelId\{}", self.0)
    }

    /// Windows の設定の「通知」に並ぶ項目のキー。最初の通知を出したときに Windows が作る。
    pub(crate) fn settings_key(&self) -> String {
        format!(
            r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\{}",
            self.0
        )
    }

    /// 終了後のクリックで exe を起動してもらうための COM のキー。
    pub(crate) fn class_key(&self) -> String {
        format!(r"Software\Classes\CLSID\{}", self.class_id_string())
    }

    pub(crate) fn class_id_string(&self) -> String {
        format!("{{{:?}}}", self.class_id())
    }

    /// COM の CLSID。ID から計算するので、アプリごとに GUID を用意しなくてよく、更新しても変わらない。
    ///
    /// 計算の仕方を変えると、出したままの通知のクリックが届かなくなる。
    pub(crate) fn class_id(&self) -> GUID {
        // 128 ビットの FNV-1a。
        let hash = self
            .0
            .bytes()
            .fold(0x6c62272e07bb014262b821756295c58d, |hash: u128, byte| {
                (hash ^ u128::from(byte)).wrapping_mul(0x0000000001000000000000000000013b)
            });
        // UUID のバージョン 8（独自の方式）とバリアントの印を付ける。
        GUID::from_u128(hash & !0xf000_c000_0000_0000_0000 | 0x8000_8000_0000_0000_0000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_ids_that_would_point_at_another_key() {
        for bad in [
            "",
            " ",
            "a b",
            r"Company\App",
            r"\",
            "a\0b",
            "a\nb",
            &"x".repeat(129),
        ] {
            assert!(AppId::new(bad).is_err(), "{bad:?} を通してしまう");
        }
        for good in ["nanaios.Example", "会社.アプリ", &"x".repeat(128)] {
            assert!(AppId::new(good).is_ok(), "{good:?} を弾いてしまう");
        }
    }

    /// 値が変わると、前の版が出した通知のクリックを受け取れなくなる。
    #[test]
    fn class_id_never_changes() {
        let id = |text| AppId::new(text).unwrap().class_id_string();
        assert_eq!(
            id("nanaios.Example"),
            "{45706246-C659-8E80-AACB-F992D0C08E52}"
        );
        assert_ne!(id("nanaios.Example"), id("nanaios.Example2"));
    }
}
