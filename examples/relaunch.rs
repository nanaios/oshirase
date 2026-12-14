//! 終了した後で通知が押されても、Windows がこの exe を起動し直して受け取る。
//!
//! ```sh
//! cargo run --example relaunch                 # 通知を出してすぐに終わる
//! cargo run --example relaunch -- unregister   # 片付ける
//! ```

// 付けないと、クリックで起動されるたびにコンソールの窓が開く。
#![windows_subsystem = "windows"]

use oshirase::{Button, Event, Notifier, Toast, launched_by_click};
use std::{sync::mpsc, thread::sleep, time::Duration};

const APP_ID: &str = "nanaios.oshirase.relaunch";

fn main() -> oshirase::Result<()> {
    if std::env::args().any(|arg| arg == "unregister") {
        return Notifier::unregister(APP_ID);
    }

    let (sender, receiver) = mpsc::channel();
    let notifier = Notifier::builder(APP_ID, "oshirase の例")
        .launch_on_click()
        .on_event(move |event| {
            let _ = sender.send(event);
        })
        .register()?;

    if launched_by_click() {
        // 登録するとすぐに、起動のきっかけになったクリックが届く。
        if let Ok(Event::Clicked(click)) = receiver.recv_timeout(Duration::from_secs(10)) {
            notifier.show(&Toast::new("起動し直して受け取りました").body(click.action))?;
        }
    } else {
        notifier.show(
            &Toast::new("このアプリはもう終了しています")
                .body("押すと起動し直します")
                .on_click("本体")
                .button(Button::new("ボタン", "ボタン")),
        )?;
    }
    // 表示の手続きが済む前に終わらないように、少しだけ待つ。
    sleep(Duration::from_secs(1));
    Ok(())
}
