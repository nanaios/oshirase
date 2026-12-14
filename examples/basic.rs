//! 返信できる通知を出して、押されるまで待つ。
//!
//! ```sh
//! cargo run --example basic
//! ```

use oshirase::{Button, Event, Input, Notifier, Toast};
use std::sync::mpsc;

const APP_ID: &str = "nanaios.oshirase.basic";

fn main() -> oshirase::Result<()> {
    let (sender, receiver) = mpsc::channel();
    let notifier = Notifier::builder(APP_ID, "oshirase の例")
        .on_event(move |event| {
            let _ = sender.send(event);
        })
        .register()?;

    notifier.show(
        &Toast::new("新しいメッセージ")
            .body("今日の 18 時、駅前で大丈夫?")
            .on_click("open")
            .input(Input::text("reply", "返信を入力"))
            .button(Button::new("送信", "reply").beside("reply"))
            .button(Button::new("了解", "ok").positive())
            .button(Button::dismiss("閉じる")),
    )?;

    println!(
        "通知を押してください。ポップアップが消えても、通知センターから押せます（Ctrl+C で終了）"
    );
    for event in receiver {
        match event {
            Event::Clicked(click) if click.action == "reply" => {
                println!("返信: {}", click.input("reply").unwrap_or_default());
                break;
            }
            Event::Clicked(click) => {
                println!("押されたもの: {}", click.action);
                break;
            }
            event => println!("{event:?}"),
        }
    }
    Notifier::unregister(APP_ID)
}
