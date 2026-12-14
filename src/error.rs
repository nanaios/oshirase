use std::{fmt, io, path::PathBuf};

/// このクレートの処理の結果。
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// このクレートの処理が返すエラー。
///
/// `windows` クレートの型は出さない。使う側の `windows` と版が違っても困らないようにするため。
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// 送り主の ID（AUMID）として使えない文字列だった。
    InvalidAppId(&'static str),
    /// Windows が正しく表示できない組み立ての通知だった。
    InvalidToast(&'static str),
    /// アイコンか画像のパスが、絶対パスではなかった。
    ///
    /// カレントフォルダはアプリの起動のされ方で変わる（クリックで起動されたときは `System32`）ので、
    /// 相対パスだと、見つからない画像が黙って抜け落ちる。
    RelativePath(PathBuf),
    /// 実行中の exe の場所が分からず、終了後のクリックに備えられなかった。
    Exe(io::Error),
    /// Windows の API が失敗した。
    Windows {
        /// HRESULT。
        code: i32,
        /// Windows の説明文。
        message: String,
    },
}

impl Error {
    pub(crate) fn windows(error: windows::core::Error) -> Self {
        Self::Windows {
            code: error.code().0,
            message: error.message(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidAppId(reason) => {
                write!(f, "通知の送り主の ID が正しくありません: {reason}")
            }
            Self::InvalidToast(reason) => write!(f, "この通知は表示できません: {reason}"),
            Self::RelativePath(path) => {
                write!(f, "画像は絶対パスで指定してください: {}", path.display())
            }
            Self::Exe(error) => write!(f, "実行中の exe の場所が分かりませんでした: {error}"),
            Self::Windows { code, message } => {
                write!(
                    f,
                    "Windows の通知の処理に失敗しました: {message} (0x{code:08X})"
                )
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Exe(error) => Some(error),
            _ => None,
        }
    }
}
