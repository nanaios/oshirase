# oshirase

Windows のトースト通知を、Rust で作った普通の exe（MSIX にパッケージ化していないもの）から出すためのクレートです。

![返信の欄と「了解」「閉じる」のボタンが付いた通知](docs/toast.png)

- ボタン、入力欄、画像、進捗バー、音、閉じるまで残るリマインダー
- 出した通知の置き換え・更新・削除
- クリックの受け取り。通知センターに移った後も、**アプリが終了した後も**受け取れます
- 通知の送り主の登録と片付け。GUID を用意したり、COM を書いたりする必要はありません

## 使い方

```toml
[target.'cfg(windows)'.dependencies]
oshirase = { git = "https://github.com/nanaios/oshirase" }
```

```rust,no_run
use oshirase::{Button, Event, Input, Notifier, Toast};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // アプリを起動するたびに登録する。登録していない送り主の通知は、Windows がエラーも出さずに捨てる
    let icon = std::env::current_exe()?.with_file_name("icon.png");
    let notifier = Notifier::builder("nanaios.Example", "サンプル")
        .icon(icon)
        .on_event(|event| {
            if let Event::Clicked(click) = event {
                println!("{} 返信: {:?}", click.action, click.input("reply"));
            }
        })
        .register()?;

    notifier.show(
        &Toast::new("新しいメッセージ")
            .body("今日の 18 時、駅前で大丈夫?")
            .on_click("open:42")
            .input(Input::text("reply", "返信を入力"))
            .button(Button::new("送信", "reply:42").beside("reply"))
            .button(Button::new("了解", "ok:42").positive())
            .button(Button::dismiss("閉じる")),
    )?;

    // ここでアプリの本来の仕事をする。notifier は、アプリが動いている間は持っておく
    std::thread::park();
    Ok(())
}
```

どの通知の何が押されたかは、`on_click` や `Button::new` に付けた文字列（`click.action`）で見分けます。

### アプリの終了後のクリックを受け取る

`launch_on_click` を付けると、終了後に通知が押されたときに Windows が exe を起動します。
起動した先でも同じように `register` を呼ぶと、そのクリックがハンドラに届きます。

```rust,no_run
use oshirase::{Notifier, launched_by_click};

fn main() -> oshirase::Result<()> {
    let notifier = Notifier::builder("nanaios.Example", "サンプル")
        .launch_on_click()
        .on_event(|event| println!("{event:?}"))
        .register()?;

    if launched_by_click() {
        // ウィンドウを出さずに用事だけ済ませて終わる、など
    }
    Ok(())
}
```

| | アプリが動いている間 | アプリの終了後 |
|---|---|---|
| 既定 | 届く（通知センターからも） | 届かない |
| `launch_on_click` | 届く（通知センターからも） | exe が起動して届く |

### 進捗バー・置き換え・削除

`tag` で名前を付けた通知は、後から書き換えたり消したりできます。

```rust,no_run
use oshirase::{Notifier, Progress, Toast};

fn download(notifier: &Notifier) -> oshirase::Result<()> {
    let progress = || Progress::new("ダウンロード中").title("video.mp4");
    notifier.show(
        &Toast::new("ファイルを保存しています")
            .progress(progress())
            .tag("download"),
    )?;

    // 通知を出し直さずに、バーだけ進める
    notifier.update("download", &progress().value(0.5))?;

    // 同じ tag で出すと、前のものと置き換わる
    notifier.show(&Toast::new("保存しました").tag("download"))?;

    notifier.remove("download")
}
```

### egui（eframe）から使う

ハンドラは Windows のスレッドから呼ばれます。チャンネルで受け渡して、画面を起こします。

```rust,ignore
let (sender, events) = std::sync::mpsc::channel();
let ctx = cc.egui_ctx.clone();
let notifier = Notifier::builder("nanaios.Example", "サンプル")
    .on_event(move |event| {
        let _ = sender.send(event);
        ctx.request_repaint();
    })
    .register()?;

// 描画のたびに events.try_recv() で受け取る
```

### アンインストールするとき

`Notifier::unregister("nanaios.Example")` を呼ぶと、登録と、残っている通知と、Windows の設定の「通知」に並んだ項目が
消えます。アンインストーラーから呼べるように、専用の起動オプションなどを用意しておきます。

## 知っておくこと

- ボタン・入力欄・選択肢は、それぞれ 5 個までです。超えると Windows は題名も本文もない通知を出すので、`show` がエラーを返します
- 利用者が通知を切っていても、`show` は `Ok` を返します。切られているかは `is_enabled` で分かります
- アイコンと画像は、手元のファイルを絶対パスで指定します。パッケージ化していないアプリの通知には、Web の画像を出せません
- `launch_on_click` は exe の場所を登録します。アプリを移したら、一度起動し直すまで、終了後のクリックは届きません
- クリックで起動された exe は、ふだんの起動と 2 つ違います。カレントフォルダが `System32` になることと、引数 `-Embedding` が付くことです。
  知らない引数をエラーにするアプリ（clap など）では、受け取れるようにしてください

## 例

```sh
cargo run --example basic      # 返信できる通知
cargo run --example progress   # 進捗バー
cargo run --example relaunch   # 終了した後のクリック
```

## 動作環境

Windows 11（ビルド 26300）の実機で確かめています。Windows 10 と、管理者として動かすアプリでは確かめていません。

## ライセンス

[MIT](LICENSE)
