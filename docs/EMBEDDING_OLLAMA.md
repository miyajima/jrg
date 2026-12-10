# Mac/Codex のローカル埋め込み検索

この設定は、Mac 上の Ollama にあるテキスト専用の8ビット版 `embeddinggemma-2:270m-q8_0-text` を、jrg の `review` で意味検索を明示した場合に使う。MCPの `search.semantic_query` またはCLIの `--semantic-query` に調査内容を指定する。初回は `ollama pull embeddinggemma-2:270m-q8_0-text` でモデルを用意する。

## 起動とモデルの保持

- `.codex/config.toml` が `JRG_EMBEDDING_ENABLED=1` を渡し、`scripts/jrg-mcp.sh` が MCP 接続ごとの Unix ソケットブリッジを起動する。
- ソケットは接続ごとの一時ディレクトリに作り、新しい接続では再利用しない。起動失敗時は `JRG_EMBEDDING_SOCKET` を設定せず字句検索へ戻る。親プロセスが異常終了した場合、ブリッジは処理中の要求を終えてから最大 5 秒後に終了する。
- ブリッジは起動時にモデルを読み込まない。jrg が埋め込み検索を要求したとき、Ollama の `POST /api/embed` が初めてモデルをロードする。
- 各埋め込み要求は `keep_alive=5m` を指定する。Ollama は同じモデルへの最後の要求から 5 分後にメモリーを解放し、次の要求で再ロードする。埋め込み要求の形式と保持時間は[Ollama の API 仕様](https://github.com/ollama/ollama/blob/main/docs/api.md#generate-embeddings)に従う。
- 使用するタグは `embeddinggemma-2:270m-q8_0-text`、ダイジェストは `c21dd30c1e38444d3b4faa091407b6fa97221447b4965d74931d43d7f09bbbfd`。
- ローカルの Ollama タグは SHA-256 ダイジェストで固定する。タグがない、またはダイジェストが違う場合は、検索結果を不正なものとして扱い jrg が字句検索へ戻る。
- 既存インストール済み jrg バイナリとの互換性のため、Unix 応答には従来の `google/embeddinggemma-2` revision を維持する。実行時の Ollama artifact は完全な SHA-256 で検証する。
- `Document` と `CodeRetrieval` の入力には[固定した Google モデル版](https://huggingface.co/google/embeddinggemma-2/blob/914f7f89142e33e77833254d9c9b90c3cef7303b/README.md)の公式タスク接頭辞を付ける。Ollama に `dimensions: 256` を指定し、256 次元の有限なベクトルだけを受け付ける。

## キャッシュとデータ

256 次元の埋め込みは `~/Library/Caches/jrg-embedding/vectors-256.sqlite3` に保存する。キャッシュキーには Ollama のモデルダイジェスト、次元、プロンプト、ウィンドウ方式と原文内容のハッシュを含める。初回検索では、以前の BF16 で生成したベクトルとは別に、必要な範囲を8ビット版で計算する。モデルがメモリーから解放されてもキャッシュは残り、ファイルを編集すると次の検索で変更部分を自動計算する。

起動スクリプトは jrg にモデルタグと次元を伝える。順位調整に使う検索履歴は、タグと次元が同じ検索で再利用する。

Ollama に送るのは localhost 内の埋め込み要求だけ。`runtime.jsonl` にはモデル識別子、件数、所要時間とエラー種別を記録し、検索語・ファイルパス・原文は記録しない。ディレクトリとファイルは所有者だけが読める権限で作る。

モデルの設定は jrg のブリッジ内にあり、保持時間の指定は jrg 自身が送る要求に適用される。

## 実機確認

2026-12-10のリリースビルド比較では、全角 `ＡＰＩ鍵` を含む1文書の `review` を各5回実行し、必要な原文を両版で取得した。Ollamaへの埋め込み要求は5回→0回、所要時間の中央値は295→209 ms、返却本文はo200k換算で204→142トークン。モデルと文書ベクトルをウォームアップしたMCP単体の比較。別の日本語の言い換えを `semantic_query` で指定すると、Ollamaへの要求1回で、字句一致しない原文候補を取得した。

2026-10-18 に Python の埋め込みテスト9件と Rust semantic テスト3件が通過した。Codex の実際の `jrg.retrieve` は `embedding=google/embeddinggemma-2` を返した。`runtime.jsonl` の 05:16:47 UTC の検索記録では、7チャンクの文書ベクトルがキャッシュ済みで、クエリ1件だけを埋め込み、合計約24msだった。別の 04:45:19 UTC の実検索では7文書を埋め込み、モデルの `load_duration` は約0.71秒だった。

この検証で使った BF16 版は OrgBrain と共有していた。最後の jrg 検索は05:16:47 UTCで、05:29:23 UTCの `/api/ps` ではモデルがロード中だった。

## 無効化と削除

`.codex/config.toml` から `env = { JRG_EMBEDDING_ENABLED = "1" }` を削除するか、値を `"0"` にすると、jrg は Unix ソケットを設定せず字句検索を使う。計測ラッパーはそのまま有効。

キャッシュも削除する場合は、jrg MCP 接続を閉じてから `~/Library/Caches/jrg-embedding` を削除する。
