//! パッケージ化（MSIX）していない普通の exe から、Windows のトースト通知を使う。
//!
//! ```no_run
//! use oshirase::{Button, Event, Notifier, Toast};
//!
//! # fn main() -> oshirase::Result<()> {
//! let notifier = Notifier::builder("nanaios.Example", "サンプル")
//!     .on_event(|event| {
//!         if let Event::Clicked(click) = event {
//!             println!("{} が押された", click.action);
//!         }
//!     })
//!     .register()?;
//!
//! notifier.show(
//!     &Toast::new("バッテリー残量が少なくなっています")
//!         .body("左 12% / 右 15%")
//!         .button(Button::new("設定を開く", "settings")),
//! )?;
//! # Ok(())
//! # }
//! ```
//!
//! # 流れ
//!
//! 1. [`Notifier::builder`] で通知の送り主を登録する。登録していない送り主の通知を、Windows は
//!    エラーも出さずに捨てる。このクレートでは、登録しないと [`Notifier`] を作れない
//! 2. [`Toast`] を組み立てて [`Notifier::show`] で出す
//! 3. クリックは、どの通知の分もまとめて [`NotifierBuilder::on_event`] のハンドラに届く。
//!    どの通知の何が押されたかは、[`Button::new`] などで付けた文字列（[`Click::action`]）で見分ける
//!
//! # クリックが届く範囲
//!
//! | | アプリが動いている間 | アプリの終了後 |
//! |---|---|---|
//! | 既定 | 届く（通知センターからも） | 届かない |
//! | [`NotifierBuilder::launch_on_click`] | 届く（通知センターからも） | Windows が exe を起動して届く |
#![cfg(windows)]

mod activator;
mod app_id;
mod error;
mod event;
mod notifier;
mod registry;
mod toast;

pub use error::{Error, Result};
pub use event::{Click, CloseReason, Event};
pub use notifier::{Notifier, NotifierBuilder, launched_by_click};
pub use toast::{Button, Input, Progress, Scenario, Sound, Toast};

/// README のコードがコンパイルできることを確かめる。
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
