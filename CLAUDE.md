# CLAUDE.md

Windows のトースト通知を、パッケージ化（MSIX）していない exe から使うためのクレート。使い方は `README.md`。

## 構成

- `src/notifier.rs`: 送り主の登録と、通知の表示・更新・削除（`Notifier`）
- `src/toast.rs`: 通知の中身と、Windows に渡す XML（`Toast` など）
- `src/activator.rs`: クリックを受け取る COM サーバー（`launch_on_click`）
- `src/app_id.rs`: 送り主の ID の検査と、CLSID の計算
- `src/registry.rs`: `HKEY_CURRENT_USER` の読み書き

## コマンド

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test                                    # README のコードもコンパイルする
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
```

`main` への push と PR で、同じものが CI（Windows）で走る。

## 方針

- コメント・ドキュメント・コミットメッセージは日本語
- 公開 API に `windows` クレートの型を出さない。使う側と `windows` の版が違っても困らないようにするため
- CLSID の計算（`AppId::class_id`）は変えない。前の版が出した通知のクリックが届かなくなる
- Windows が成功を返しながら正しく表示しない組み立てを見つけたら、`Toast::check` で弾く

## Windows の挙動

ドキュメントにないか、食い違うもの。2026-12-14 に Windows 11 ビルド 26300 の実機で確かめた。

- 送り主を登録していないと、`Show` は成功を返し、`Failed` も `Dismissed` も来ないまま、何も出ない
- `Setting()` は、最初の 1 件を出すまで `0x80070490`（見つからない）になる
- ボタン・入力欄・選択肢のどれかが 6 個以上だと、`Show` は成功を返し、題名も本文もない通知が出る
- COM サーバーがあると、1 回のクリックが COM と `Activated` イベントの両方に届く（COM が先）。
  ポップアップ・通知センター・終了後のすべてが COM に届くので、そのときは `Activated` を購読しない
- `activationType` が `protocol` と `system` のボタンは、COM には届かず、`Activated` には届く。`Toast::handled_by_windows` で
  COM の側にそろえている
- 進捗バーの XML に値を直接書くと、`Update` は成功を返すのに表示が変わらない。`{…}` のバインドにする
- 進捗バーの更新の番号は、仕様では一番大きいものが勝つことになっているが、小さい番号でも書き換わった。
  仕様どおりに動く版でも困らないように、いつでも書き換わる 0 を使っている
- COM サーバーがなくても、通知は通知センターに残る（古い MS のドキュメントには、残らないとある）
- COM に起動された exe のカレントフォルダは `C:\WINDOWS\system32`。相対パスの画像は、黙って抜け落ちないようにエラーにしている
- ほぼ一色の画像をアイコンにすると、色が反転して出ることがある（条件は分かっていない）

## 実機で確かめるとき

- Claude デスクトップアプリから起動したプロセスは、レジストリへの書き込みが仮想化される。送り主の登録が Windows に見えず、
  通知が何も言わずに出ない。WMI の `Win32_Process.Create` で、コンテナの外から起動する。
  単体テストは、仮想化されたままでも通る
- 通知の窓は、UI Automation のルートの直下には出てこない。`FindWindowEx` で `Windows.UI.Core.CoreWindow` を列挙し、
  `ShellExperienceHost` のものから `NormalToastView` を探すと、文字を読んだりボタンを押したりできる
- 試した送り主は `Notifier::unregister` で片付ける
