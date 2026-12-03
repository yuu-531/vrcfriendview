# vrcfriendview

VRChatコンパニオンの初期開発版です。現在は疑似イベントでコアの挙動を確認できるCLIを提供します。

```powershell
cargo run --offline -- replay fixtures/session.txt
cargo test --offline --workspace
```

シナリオの `expect-save` は保存結果が期待と異なるとエラーで終了します。`save world` と `save avatar` では実際の結果だけを表示します。既定では実行中のメモリに保存します。`--favorites-dir <directory>` を指定すると、同じディレクトリーを再利用したときにお気に入りの重複を検出できます。繰り返し実行する永続化シナリオでは `save` を使ってください。

| クレート | 担当 |
|---|---|
| domain | IDと観測状態 |
| app-core | イベント適用、保存可否、保存先とのインターフェース |
| adapters | シナリオ読込、開発用のインメモリ保存 |
| vrcfriendview | CLIと操作ごとの診断出力 |

実アカウントでの接続、SQLite・フォルダー管理、VRCX移行、デスクトップUI、SteamVRは今後の実装対象です。初版の公開には設計書の必須条件を適用します。

## VRCX参照実装

比較対象は VRCX v2026.11.14（20fe6963f0b7acb164c3c6dc4b09ff025fe3caeb）。タグとSHAはリリースで確認しました。固定版のソース本文は取得できなかったため、下表は取得できた master の本文に基づきます。Rust側は確認できた挙動を独自実装しています。参照元の著作権表示とMITライセンス全文は LICENSE-VRCX に収録しています。 [タグのコミット](https://github.com/vrcx-team/VRCX/commit/20fe6963f0b7acb164c3c6dc4b09ff025fe3caeb) · [VRCXのライセンス](https://github.com/vrcx-team/VRCX/blob/master/LICENSE)

| 処理 | 確認した実装 |
|---|---|
| フレンドの初期一覧 | オンラインとオフラインのページを取得し、初期状態を本人の状態別フレンド一覧で補う。 [src/api/friend.ts](https://github.com/vrcx-team/VRCX/blob/master/src/api/friend.ts) · [src/stores/friend.js](https://github.com/vrcx-team/VRCX/blob/master/src/stores/friend.js) |
| フレンドの差分と再接続 | Pipelineの friend-online / friend-offline / friend-active / friend-location などを処理。異常切断からの復帰時にフレンド一覧を更新。 [src/services/websocket.js](https://github.com/vrcx-team/VRCX/blob/master/src/services/websocket.js) |
| 本人の初期取得 | GET /auth/user の結果をログイン成功処理に渡す。 [src/stores/auth.js](https://github.com/vrcx-team/VRCX/blob/master/src/stores/auth.js) |
| 着用IDの更新 | user-update の content.user を適用。currentAvatar の変更を判定し、着用履歴などを更新。 [src/services/websocket.js](https://github.com/vrcx-team/VRCX/blob/master/src/services/websocket.js) · [src/coordinators/userCoordinator.js](https://github.com/vrcx-team/VRCX/blob/master/src/coordinators/userCoordinator.js) · [src/coordinators/userSessionCoordinator.js](https://github.com/vrcx-team/VRCX/blob/master/src/coordinators/userSessionCoordinator.js) |
| QR認証候補 | デバイスコードの発行からブラウザー承認へ進む処理がある。このアプリで利用できる条件と、その後の認証済みAPI利用は未確認。 [src/api/auth.ts](https://github.com/vrcx-team/VRCX/blob/master/src/api/auth.ts) |

## 匿名サンプルによる検証

    cargo run --offline -- replay fixtures/remote-session.txt
    cargo test --offline -p adapters --test remote

サンプルは応答とPipelineから必要な項目を抽出済みのテキストです。HTTP・WebSocketの受信とJSON解析は未接続です。接続ごとに一覧を置換し、以前の接続の通知を無視します。本人の着替え通知で保存を保留し、その後の本人照会が通知されたIDと一致した時点で保存を再開します。通信層では、着替え通知より前に出した応答と、後続の着替えで不要になった応答を破棄する必要があります。位置は非公開を区別し、取得できた場合はワールドIDまで扱います。参加可否は未判定です。

VRChatのガイドラインでは認証情報、トークン、セッションデータの要求・保存を制限しており、OAuthは提供されていません。実アカウントでの遠隔取得には、許容される認証方式の確認が必要です。オフラインで利用できる経路は匿名サンプルと開発用ローカル保存です。公式Webの確認はブラウザーから利用できます。 [VRChat Creator Guidelines](https://hello.vrchat.com/creator-guidelines#api-usage-bots) · [VRChat公式Web](https://vrchat.com/home)

app-core に4種の表示先判定と、既定150,000,000バイトのメモリ解放判定を追加しました。メモリ上限・無効化・解放順は Rust API で変更できます。設定ファイル・設定画面、Windowsの Private Working Set 計測、実際の表示資源の解放は未接続です。Windows UI、SteamVRオーバーレイと入力、VRCXの分類・メモ・履歴のトランザクション移行は初版までの残作業です。

## WindowsデスクトップUI

    cargo run --offline -- desktop
    cargo run --offline -- desktop --favorites-dir target/desktop-favorites

引数なしでも起動します。起動時に匿名サンプルの初期状態を表示し、「次のサンプルイベント」でフレンドの状態変化、着替え、切断、再接続を確認できます。「お気に入りに保存」は着用IDの確認中と切断中は無効です。既定ではメモリに保存し、保存先を指定すると再起動後も保存済みのIDを識別します。

## VRCXのSQLite移行と着用アバターの取り込み

既存の出力先の実行ファイルが起動中で上書きできない場合は、終了後に通常どおりビルドするか、コマンドに `--target-dir target/vertical-ui` を付けて実行します。

    cargo run --offline -- import-vrcx <VRCX.sqlite3> <移行先.sqlite3>
    cargo run --offline -- import-vrcx <VRCX.sqlite3> <移行先.sqlite3> --commit
    cargo run --offline -- osc 9001 <移行先.sqlite3>

移行は既定でプレビューです。確定時に分類付きのフレンド・アバター・ワールドのお気に入り、フレンドメモ、ワールド訪問履歴をトランザクションで保存します。移行先の既存メモを保持し、同じ分類への再取り込みは重複扱いにします。別のアカウントには別の移行先を指定してください。VRCXの元DBは読み取り専用で開きます。ローカルお気に入り、メモ、ワールド訪問履歴のスキーマを参照しました。 [VRCXのDB定義](https://github.com/vrcx-team/VRCX/blob/master/src/services/database/index.js)

OSCモードはIPv4ループバックの指定ポートで、VRChat本体のアバター読み込み通知を待ちます。VRChatのOSCを有効にし、アバターを読み込むと対象IDを取得する方式です。通知は着用の継続や切断を知らせる仕組みを持たないため、この試作では60秒経過後に保存を保留します。OSCを有効にしたVRChatとの受信確認は未実施です。 [VRChatのOSC Avatar Parameters](https://docs.vrchat.com/docs/osc-avatar-parameters)

## 設定と診断

    cargo run --offline -- diagnose
    cargo run --offline -- diagnose <設定ファイル> [openvr_api.dllの絶対パス]

設定ファイルの例です。上限を無効化するには、`memory-limit-mb=off` を指定します。

    display=automatic
    memory-limit-mb=150
    release-order=desktop,steamvr,images

診断コマンドは設定値と自プロセスのPrivate Working Setを表示します。DLLを指定するとOpenVRランタイムとHMDの検出結果も表示します。表示の自動切替とリソースの自動解放は、診断結果とまだ連動していません。実アカウントの遠隔フレンド取得、SteamVRダッシュボードの描画・入力、移行後の分類・メモ・履歴を閲覧する画面は未実装です。

### デスクトップから取り込む

「設定」→「VRCXから取り込む…」から元のSQLiteファイルを選択します。現在開いているプロファイルがあれば、そのプロファイルへ追加します。プロファイルを開いていない場合は、移行先を選択します。追加予定件数と既存・重複件数を確認してから確定してください。移行先は次回も `desktop --profile-db <移行先.sqlite3>` で開けます。

## フレンドメモ・お気に入り・ワールド保存

SQLiteプロファイルを使用している場合、フレンドを選択して「メモを保存」で編集を永続化できます。未保存の編集は起動中の下書きです。お気に入り画面では、IDまたは分類名で検索し、フレンド・ワールド・アバターのIDを直接追加できます。

    cargo run --offline -- world-log <output_logファイル> <プロファイル.sqlite3>
    cargo run --offline -- world-log <output_logファイル> <プロファイル.sqlite3> --osc 9001

起動後に指定したVRChatログに追記された行を読みます。参加の開始時に保存を保留し、対応する参加完了行を受け取るとワールドIDを保存できます。インスタンス識別子や招待情報は保存データに含めません。現在は利用者が指定した1ファイルを追跡し、VRChat再起動時に自動で最新ファイルへ切り替える機能はありません。現行クライアントへの対応は実アカウントで未検証です。 [VRCX LogWatcher](https://github.com/vrcx-team/VRCX/blob/master/Dotnet/LogWatcher.cs)

## デスクトップのVRChat本人確認（試験実装）

起動時の「アカウント」画面で、VRChat API向けのアプリ連絡先を入力し、「API接続（試験）」を押します。環境変数 `VRCFRIENDVIEW_API_CONTACT` は連絡先の初期値として引き続き使えます。既定のブラウザーでVRChatのデバイス承認画面が開きます。承認時の応答に状態別フレンドIDが含まれている場合、フレンド画面に前回値として表示します。アプリはパスワードを入力させず、認証Cookieを永続化しません。再起動後は再承認が必要です。

デバイスコード発行と承認状況の確認はVRCXの公開実装を参照しました。模擬のAPI応答で承認待ちと本人確認の成功を検証しています。実アカウントでの承認と、第三者アプリからのこの経路の利用条件は未確認です。 [VRCXのデバイス認証実装](https://github.com/vrcx-team/VRCX/blob/master/src/api/auth.ts) · [VRChatのAPI利用ガイドライン](https://hello.vrchat.com/creator-guidelines#api-usage-bots)

### ログフォルダーの監視とバックアップ

`world-log` の最初の引数は、ファイルのほか `output_log_*.txt` が置かれているフォルダーも指定できます。新しい名前のログが作られたら切り替え、確認できたワールド訪問を履歴に追加します。「同席プレイヤー」には、監視開始後のログにユーザーID付きで記録された参加者を表示します。プロファイルを開いているときは「設定」→「バックアップ…」でSQLiteのスナップショットを作成できます。バックアップは既存ファイルを上書きしません。

### デスクトップから設定する

「設定」タブで表示モード、メモリ上限、解放順を変更して保存できます。上限欄の `off` は無効を表します。`--settings <ファイル>` を指定したときはそのファイルを読み書きします。SQLiteプロファイルの既定は隣の `<名前>.settings.txt`、通常起動の既定は `%LOCALAPPDATA%\vrcfriendview\settings.txt` です。メモリ上限はWindowsデスクトップの一覧表示に適用されます。表示モードとSteamVRの自動切替の連動は未実装です。

メモリ監視は1秒ごとに自プロセスのPrivate Working Setを読みます。上限に達するとデスクトップに表示する行と選択中のメモ表示を破棄し、「一覧を再表示」を表示します。ローカルの保存データとセッション状態は保持します。再表示後は15秒間の猶予を設け、上限を無効化して保存した場合は休止中の一覧を即時に再表示します。SteamVRの描画資源と画像キャッシュの解放は今後の実装対象です。
### ログイン後のフレンドAPI

ブラウザー承認後、同じ通信プロセス内のセッションで `GET /auth/user/friends` のオンライン・オフライン両方のページを取得します。成功後は約60秒間隔で更新し、一時エラーでは前回値を表示して再試行します。位置が見える場合はワールドIDを表示し、非公開と区別します。認証Cookieはファイルに書き出さず、「ログアウト」で通信プロセスを終了します。WebSocketの差分更新、インスタンスの参加可否、実サービスでのログイン承認とCookieの発行は未検証です。
### 起動時のログイン案内と Windows アイコン

デスクトップ起動時はウィンドウ内にアカウント画面を表示します。「後で」を選ぶとホームを開きます。再度ログインするには左の「アカウント」を選びます。アプリ専用のコンソールは起動時に最小化します。既に開いているターミナルから起動したときは、そのターミナルを共有します。

アイコン原画は組み込みの ImageGen で作成し、Windows向けの複数サイズのICOに変換しています。ビルド時は Windows SDK のリソースコンパイラを使用します。

生成プロンプト

> Generate one original Windows desktop app icon, square, transparent outside the rounded-square shape. A navy tile with bold cyan and icy-white overlapping speech bubbles suggesting friends connected across virtual worlds, one tiny electric-blue dot as an online status. Minimal vector-like geometry, calm dark mode palette, strong simple silhouette legible at 16 pixels. No letters, no text, no imitation of any existing app logo, no drop shadow outside the tile. Fill about 90% of canvas, centered.

承認されたユーザーIDごとに別のSQLiteプロファイルを作成します。アカウント画面の一覧から保存済みプロファイルを開けます。オンライン取得を開始する場合は、そのアカウントに切り替えたVRChat公式Webでブラウザー承認を行います。オンライン接続は一度に1アカウントです。API向け連絡先は設定ファイルの隣に保存し、VRChatのパスワードや認証Cookieは保存しません。
一般的なWebログインは「アカウント」→「公式サイトでログイン」から開けます。メールやパスワード、2段階認証はVRChatの公式サイトで扱います。公式サイトのログイン状態はデスクトップのフレンドAPIには引き継がれません。アプリ内の遠隔フレンド取得には「API接続（試験）」での承認が別途必要です。
## VRCX固定版の移植調査

比較対象の `v2026.11.14` を取得し、コミット `20fe6963f0b7acb164c3c6dc4b09ff025fe3caeb` と照合しました。以下は取得した固定版のソースに基づきます。 [固定コミット](https://github.com/vrcx-team/VRCX/commit/20fe6963f0b7acb164c3c6dc4b09ff025fe3caeb)

| 領域 | VRCX固定版で確認した処理 | Rust版への対応 |
|---|---|---|
| 認証 | QRは設定を取得し、デバイスコード発行、承認待ち、本人情報取得の順。パスワード方式と2FAは別経路。Windows側は共有HTTPクライアントのCookieコンテナを利用。 | 承認待ち・速度調整・本人確認を反映。通信セッションの永続化は行わない。 [QR処理](https://github.com/vrcx-team/VRCX/blob/20fe6963f0b7acb164c3c6dc4b09ff025fe3caeb/src/views/Login/components/QrLogin.vue) · [WebApi](https://github.com/vrcx-team/VRCX/blob/20fe6963f0b7acb164c3c6dc4b09ff025fe3caeb/Dotnet/WebApi.cs) |
| フレンド・着用ID | 一覧は50件ずつ、オンラインとオフラインを取得。WebSocket復帰時に再取得し、位置イベントと本人更新を適用。 | RESTのページサイズを合わせた。WebSocketの実接続と着用IDの本人更新は追加対象。 [一覧取得](https://github.com/vrcx-team/VRCX/blob/20fe6963f0b7acb164c3c6dc4b09ff025fe3caeb/src/stores/friend.js) · [イベント](https://github.com/vrcx-team/VRCX/blob/20fe6963f0b7acb164c3c6dc4b09ff025fe3caeb/src/services/websocket.js) |
| SQLite | ローカルのお気に入り・メモ・ログに加え、ユーザーIDから生成した接頭辞付きのフレンド履歴やフィードを持つ。 | 既存の移行に加えて、接頭辞付き履歴の選択と移行が必要。 [DB定義](https://github.com/vrcx-team/VRCX/blob/20fe6963f0b7acb164c3c6dc4b09ff025fe3caeb/src/services/database/index.js) |
| UI | Vue側のルートでフィード、フレンドの現在地、ログ、検索、ダッシュボード、種類別お気に入り、通知などを分離。WindowsにはCefSharpホストがある。 | ルート表を画面の互換確認に使い、ウィンドウのデザインはRust版で改善する。 [ルート表](https://github.com/vrcx-team/VRCX/blob/20fe6963f0b7acb164c3c6dc4b09ff025fe3caeb/src/plugins/router.js) · [Windowsホスト](https://github.com/vrcx-team/VRCX/blob/20fe6963f0b7acb164c3c6dc4b09ff025fe3caeb/Dotnet/VRCX-Cef.csproj) |
| SteamVR | C#側がOpenVRダッシュボードを生成し、テクスチャを渡してポインター入力を有効化。 | Rust側はランタイム診断まで。描画・入力・終了処理の移植が必要。 [OpenVR実装](https://github.com/vrcx-team/VRCX/blob/20fe6963f0b7acb164c3c6dc4b09ff025fe3caeb/Dotnet/Overlay/Cef/VRCXVRCef.cs) |
