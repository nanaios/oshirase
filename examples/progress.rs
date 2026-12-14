//! 進捗バーを進めて、終わったら完了の通知に置き換える。
//!
//! ```sh
//! cargo run --example progress
//! ```

use oshirase::{Notifier, Progress, Sound, Toast};
use std::{thread::sleep, time::Duration};

const APP_ID: &str = "nanaios.oshirase.progress";

fn main() -> oshirase::Result<()> {
    let notifier = Notifier::builder(APP_ID, "oshirase の例").register()?;
    let progress = || Progress::new("ダウンロード中").title("video.mp4");

    notifier.show(
        &Toast::new("ファイルを保存しています")
            .progress(progress())
            .sound(Sound::Silent)
            .long()
            .tag("download"),
    )?;
    for step in 1..=10 {
        sleep(Duration::from_millis(700));
        let value = f64::from(step) / 10.0;
        if !notifier.update("download", &progress().value(value))? {
            println!("通知が閉じられました");
            break;
        }
    }
    notifier.show(&Toast::new("保存しました").body("video.mp4").tag("download"))?;

    sleep(Duration::from_secs(5));
    Notifier::unregister(APP_ID)
}
