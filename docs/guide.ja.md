<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# `jlreq`の使い方

`jlreq`はUTF-8の本文とメモリー上のフォントを受け取り、描画順のグリフと物理座標を`TextLayout`にまとめます。
組版結果には、本文のバイト範囲、使用フォント、診断も含まれます。
字形のラスタライズ、PDFやGPUへの出力、描画はレンダラーが担います。

`jlreq-core`はシェーピング済みのクラスタを組版します。
`jlreq-conformance`は段落と文書の組版結果を検査します。

## ソースから使う

バージョン0.1.0は未公開です。
アプリのディレクトリと同じ階層にソースを取得します。

```sh
git clone https://github.com/34dipity/jlreq.git
cd jlreq
mise install
```

アプリのディレクトリに移動し、ローカルの`jlreq`を依存関係に追加します。

```sh
cargo add --path ../jlreq/crates/jlreq
```

OSからフォントを探す場合は`system-fonts`を有効にします。

```sh
cargo add --path ../jlreq/crates/jlreq --features system-fonts
```

`jlreq`はRust 1.88以降、`jlreq-core`と`jlreq-conformance`はRust 1.85以降で使えます。
各クレートはフォントを含みません。
実行例には[Noto Sans JP](https://fonts.google.com/noto/specimen/Noto+Sans+JP)などのフォントファイルのパスを第1引数に渡します。
`just examples`は文書の用例をコンパイルし、実行対象の用例にテスト用フォントを渡します。

## 最短の利用手順

```rust
use jlreq::{FontLibrary, FontSize, LayoutOptions, LineExtent};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let font_path = std::env::args()
        .nth(1)
        .ok_or("フォントファイルを指定してください（例: NotoSansJP-Regular.otf）")?;

    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(font_path)?)?;
    let options = LayoutOptions::new(LineExtent::try_new(240.0)?, FontSize::try_new(16.0)?);
    let layout = jlreq::layout("日本語組版", &fonts, options)?;

    for glyph in layout.glyphs() {
        if let Some(font) = layout.font(glyph.font_id()) {
            let transform: jlreq::CoordinateTransform = glyph.transform();
            let advance: jlreq::Displacement = glyph.advance();
            let _draw = (
                font.bytes(),
                font.face_index(),
                glyph.glyph_id(),
                glyph.draw_origin(),
                glyph.font_size_26_6().units(),
                glyph.variations(),
                font.synthesis(),
                transform,
                advance.x_26_6(),
                advance.y_26_6(),
            );
        }
    }
    Ok(())
}
```

`TextLayout`はグリフが参照する`FontResource`だけを保持します。
フォントIDは連番とは限りません。
`layout.font(glyph.font_id())`でフォントを取得します。
別の`FontLibrary`が発行したIDを渡すと、`layout.font`は`None`を返します。

## 座標系

物理座標は画面の座標です。
**+xが右、+yが下**で、原点はレイアウトごとに一つ、最初の行の先頭にあります。
行に沿う軸をinline軸、行から行へ進む軸をblock軸と呼び、どちらが画面のどの軸になるかは書字方向で決まります。

| | `HorizontalTb` | `VerticalRl` |
| --- | --- | --- |
| inline軸（行に沿う） | +x | +y |
| block軸（行から行へ） | +y | **−x** |

`VerticalRl` のblock軸だけが画面の軸を逆向きに進みます。
後の行ほど `x` が小さくなります。

`GlyphPlacement::origin` はそのセルの **inline始端・block終端** の角です。
横組なら左辺と **下辺**、縦組なら**右辺**と上辺になります。
`draw_origin` はそこにシェーパーのオフセットを足した点です。

**どちらもベースラインではありません。
** アウトラインをそのまま置くと、block方向に descent一つぶんずれます。
日本語フォントなら概ね1em の1割で、ヒンティングの誤差に見える程度に小さく、下線をすべてずらす程度には大きい量です。
`FontMetrics::descent` はem比の負値なので、それがそのまま補正になります。

<!-- jlreq-example: baseline -->
```rust
use jlreq::{FontLibrary, FontMetrics, FontResource, FontSize, LayoutOptions, LineExtent};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let font_path = std::env::args()
        .nth(1)
        .ok_or("pass a font file, e.g. NotoSansJP-Regular.otf")?;

    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(font_path)?)?;
    let options = LayoutOptions::new(LineExtent::try_new(240.0)?, FontSize::try_new(16.0)?);
    let layout = jlreq::layout("日本語組版", &fonts, options)?;

    for glyph in layout.glyphs() {
        let cell = glyph.cell_bounds();
        let descent = layout
            .font(glyph.font_id())
            .and_then(FontResource::metrics)
            .map_or(0.0, FontMetrics::descent);
        // Where a rasterizer puts the outline's own origin.
        let _baseline = (
            cell.x(),
            cell.y() + cell.height() + descent * glyph.font_size(),
        );
    }
    Ok(())
}
```

セルのadvanceは、隣のセルまでの距離とは別の数です。
組版が境界に配分した四分アキは両側の advanceに分けて計上され、縦中横の2文字は同じinline座標を共有します。
advanceを足し合わせて位置を求めると、前者は同じアキを二度置き、後者は与えられていない1emを使います。
詳細は [`docs/design/geometry.md`](design/geometry.md) にあります。

`jlreq::verify::inspect` はこの契約に対して任意のレイアウトを検査し、panicではなく型付きの違反リストを返します。
テストからも、fuzzターゲットからも、エディタからも同じ問いを立てられます。
[`render_svg`](../crates/jlreq/examples/render_svg.rs) の例は、セルを描いたうえで上の式が導くベースラインに実際の文字を置くので、読み違いが議論ではなく見た目で分かります。

## 描画契約

レンダラーは、各グリフについて次の情報をそのまま利用できます。

- `draw_origin`: シェーパーのオフセットを反映済みの物理描画原点（ベースラインではありません。
  上の「座標系」を参照）
- `font_size` / `font_size_26_6`: シェーピングに用いた実効文字サイズ
- `variations`: グローバル値、システムフォント既定値、span値をタグ単位で統合した軸
- `FontResource::synthesis`: 可変軸では表せない合成太字と傾斜
- `FontResource::metrics`: em比のascent/descent/x-height/cap height/下線位置と太さ。
  下線・取り消し線・ベースライン合わせに使い、実効サイズを掛けてレイアウト単位へ換算します
- `transform`: 縦書き回転または縦中横の局所変換

同じrunのグリフは実効軸の配列を共有します。
軸値は公開境界で26.6固定小数へ量子化され、同じ固定小数値は `Eq` と `Hash` でも同一です。
OpenTypeタグは4バイトの `0x20..=0x7e` で、空白は末尾のパディングにだけ使えます。

## セル境界とインク境界

`GlyphPlacement::cell_bounds`、`TextLine::bounds`、`TextLayout::bounds` は、組版セルの物理境界です。
空白のadvance、ルビなどの注釈セル、空行のblock extentを含みます。
これは字形アウトラインのインク境界ではありません。
クリッピング、衝突判定、装飾線をインクに合わせる場合は、選択したface、サイズ、軸、合成状態からレンダラー側でアウトライン境界を取得してください。

## 組版ポリシー（Style）

JLReq 2020 が選択肢として示すすべての項目 — 禁則の厳しさ、ぶら下げ、ルビのはみ出し、詰め伸ばしの優先順など — は、型付きの `Style` 1値にまとまっています。
`Style::jlreq_2020()`（既定）のほか、`book_2020()`、`magazine_2020()`、
`newspaper_2020()`、`jis_reading_2020()` の公開プロファイルがあり、
`StyleBuilder` で個別の選択だけを上書きできます。

```rust no_run
use jlreq::{FontLibrary, FontSize, LayoutOptions, LineExtent, Style};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let font_path = std::env::args()
        .nth(1)
        .ok_or("フォントファイルを指定してください")?;
    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(font_path)?)?;

    let options = LayoutOptions::new(LineExtent::try_new(200.0)?, FontSize::try_new(16.0)?)
        .with_style(Style::book_2020());
    let book = jlreq::layout("行末の約物処理はプロファイルで変わります。", &fonts, options)?;
    let _ = book.lines().len();
    Ok(())
}
```

## span、縦書き、9つの行内構造

`DocumentBuilder` はUTF-8バイト範囲に `SpanStyle` を設定し、明示改行（必須・任意・禁止）、9つのJLReq構造を型付きで受け付けます。
ルビ・圏点・合印・添え字の注釈文字列は自動でシェーピングされます。
振分けは範囲内のクラスタを自動で均等割りするので、
分割位置を自分で決めたいときだけ `mandatory_break` を範囲内に置きます。

| 構造 | ビルダーメソッド |
| --- | --- |
| モノ／グループ／熟語ルビ | `mono_ruby`, `group_ruby`, `jukugo_ruby`, 明示runの `ruby` |
| 縦中横 | `tate_chu_yoko` |
| 圏点 | `emphasis_dots` |
| 割注 | `warichu` |
| 振分け | `furiwake` |
| 字取り | `jidori` |
| 合印 | `reference_mark` |
| 添え字 | `script`（上付き・下付きは配置に反映されます） |
| 数式 | `formula` |

```rust no_run
use jlreq::{
    DocumentBuilder, FontLibrary, FontSize, LayoutOptions, LineExtent, SpanStyle, WritingMode,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let font_path = std::env::args()
        .nth(1)
        .ok_or("フォントファイルを指定してください")?;

    let mut document = DocumentBuilder::new("漢字12\n漢字\n漢字");
    document.span(0..6, SpanStyle::plain().with_font_size(FontSize::try_new(24.0)?))?;
    document.group_ruby(0..6, "かんじ")?;
    document.tate_chu_yoko(6..8)?;
    document.mono_ruby(9..15, ["かん", "じ"])?;
    document.jukugo_ruby(16..22, ["かん", "じ"])?;

    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(font_path)?)?;
    let options = LayoutOptions::new(LineExtent::try_new(240.0)?, FontSize::try_new(16.0)?)
        .with_writing_mode(WritingMode::VerticalRl)
        .with_line_gap(2.0)?;
    let _layout = jlreq::layout_document(&document.build()?, &fonts, options)?;
    Ok(())
}
```

`SpanStyle` は書体（family）、サイズ、言語、OpenType機能・可変軸に加えて、意味役割（`TextRole`: 小数点、位取り、文中・文末の区切り約物など。
`Plain` は推論自体を止めます）と仮想ボディ（`MetricsFrame`: 全角・プロポーショナル・半角。
既定のヒューリスティクスが判定しない文字種の逃げ道です）を指定できます。

## 段落スタイル（字下げ・版面・そろえ・widow）

`ParagraphStyle` は、範囲が完全に含む各段落へ、版面（行長）、そろえ、組版ポリシー、
字下げ、段落末の孤立行（widow）方針、タブストップを個別に上書きします。
文書全体の既定値は `LayoutOptions` 側の `with_first_line_indent` / `with_widow` / `with_tab_stops` です。

```rust no_run
use jlreq::{
    Alignment, DocumentBuilder, FontLibrary, FontSize, LayoutOptions, LineExtent, ParagraphStyle,
    Widow,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let font_path = std::env::args()
        .nth(1)
        .ok_or("フォントファイルを指定してください")?;

    let text = "見出し\n本文の一段落目です。\n引用の段落です。";
    let heading = 0..9;
    let body = 10..40;
    let quote = 41..text.len();

    let mut document = DocumentBuilder::new(text);
    document.paragraph_style(
        heading,
        ParagraphStyle::new().with_alignment(Alignment::Center),
    )?;
    document.paragraph_style(
        body,
        ParagraphStyle::new()
            .with_first_line_indent(16.0)?
            .with_widow(Widow::MinimumClusters(2)),
    )?;
    document.paragraph_style(
        quote,
        ParagraphStyle::new().with_line_extent(LineExtent::try_new(240.0)?),
    )?;

    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(font_path)?)?;
    let options = LayoutOptions::new(LineExtent::try_new(320.0)?, FontSize::try_new(16.0)?);
    let layout = jlreq::layout_document(&document.build()?, &fonts, options)?;
    for line in layout.lines() {
        let _ = (line.paragraph_index(), line.is_first_in_paragraph());
    }
    Ok(())
}
```

## タブ組（小数点そろえを含む）

`with_tab_width` の等間隔ラダーに加えて、`TabStop` で明示位置と4種のそろえ（開始・中央・終了・指定文字＝小数点そろえ）を指定できます。
単位は他の長さと同じ量子化済み `f32` です。

```rust no_run
use jlreq::{FontLibrary, FontSize, LayoutOptions, LineExtent, TabAlignment, TabStop};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let font_path = std::env::args()
        .nth(1)
        .ok_or("フォントファイルを指定してください")?;
    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(font_path)?)?;

    let stops = [
        TabStop::try_new(96.0, TabAlignment::Start)?,
        TabStop::try_new(200.0, TabAlignment::Character('.'))?,
    ];
    let options = LayoutOptions::new(LineExtent::try_new(320.0)?, FontSize::try_new(16.0)?)
        .with_tab_stops(stops);
    let layout = jlreq::layout("A\t3.14", &fonts, options)?;
    let _ = layout.glyphs().count();
    Ok(())
}
```

## フォント登録とフォールバック

`register_font` はフォント自身の `name` テーブルから書体名を導出するので、そのまま `SpanStyle::with_family` の対象になります。
明示のメタデータが必要なときは `register_face` を使ってください。
primaryは `.notdef` の供給元になり、
`set_fallback_order` で優先順を固定できます。
拡張書記素（異体字シーケンスを含む）を丸ごとカバーする最初のフォントが選ばれ、どれも覆えない場合は範囲を保持したまま primaryの `.notdef` が出力され、`font.missing-glyph` が診断として報告されます。
どのフォントも名乗らない書体を要求したspanには `font.unknown-family` が報告されます。

## 編集UI（キャレット・選択・単語）

`hit_test` は `(byte_offset, affinity)` を返します。
caretを戻すときは両方を `caret_rect` に渡してください。
`Affinity` を省くと、折返し位置、改行、bidi境界のどちら側かを一意に決められません。
レイアウトはエディタ操作一式も備えます。

- `next_visual_caret` / `prev_visual_caret`: 見た目の並び順で1つ進む・戻る（bidiでも視覚順、行末では次の行へ続きます）
- `caret_previous_line` / `caret_next_line`: インライン位置を保ったまま隣の行へ（縦書きでは隣の列に相当します）
- `next_grapheme_boundary` / `prev_grapheme_boundary`: 結合文字や絵文字を壊さないカーソル単位
- `word_range_at` / `sentence_range_at`: 辞書ベースの分かち書きで、日本語のダブルクリック選択がそのまま動きます
- `GlyphPlacement::construct`: グリフが属する構造の序数。
  `Document::construct` と突き合わせれば「ルビごと選択」が1回の照会で書けます
- `selection_rects` は視覚順で連続する選択runごとの矩形（bidiの未選択領域を覆わない厳密形）、`selection_rects_filled` は行末まで塗るエディタ向けの形です

```rust no_run
use jlreq::{FontLibrary, FontSize, LayoutOptions, LineExtent};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let font_path = std::env::args()
        .nth(1)
        .ok_or("フォントファイルを指定してください")?;
    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(font_path)?)?;
    let options = LayoutOptions::new(LineExtent::try_new(160.0)?, FontSize::try_new(16.0)?);
    let layout = jlreq::layout("これは日本語の文章です。", &fonts, options)?;

    let hit = layout.hit_test_xy(20.0, 8.0)?;
    let caret = layout.caret_rect(hit.byte_offset(), hit.affinity());
    let word = layout.word_range_at(hit.byte_offset());
    let next = layout.next_visual_caret(hit.byte_offset(), hit.affinity());
    let below = layout.caret_next_line(hit.byte_offset(), hit.affinity());
    let filled = layout.selection_rects_filled(0..layout.source().len());
    let _ = (caret, word, next, below, filled);
    Ok(())
}
```

## エラーと診断

不正な入力や資源上限は部分結果なしの `LayoutError` になり、`code()`（安定した機械可読コード）、`message()`（安定した一文の説明）、`range()`（責任範囲）を持ちます。
完全なレイアウトと両立する事象 — グリフ欠落、行あふれ、widow、未知の書体名 — は `TextLayout::diagnostics` に載ります。
コードの一覧は [`error-codes.md`](error-codes.md) に固定されています。

[`LayoutError::CoreComposition`](error-codes.md#composition-errors) · [`Diagnostic::message()`](error-codes.md#layout-diagnostics) · [`diagnostics.rs`](../crates/jlreq/examples/diagnostics.rs)

## ページ・段組に流し込む（block軸の分割）

```rust,no_run
# use std::error::Error;
use jlreq::{FontLibrary, FontSize, LayoutOptions, LineExtent, RegionPlan};

# fn main() -> Result<(), Box<dyn Error>> {
# let mut fonts = FontLibrary::new();
# fonts.register_font(std::fs::read("font.ttf")?)?;
let options = LayoutOptions::new(LineExtent::try_new(240.0)?, FontSize::try_new(16.0)?);
let layout = jlreq::layout("本文…", &fonts, options)?;

let plan = RegionPlan::builder(480.0)?    // 1区画の block 方向の大きさ
    .line_gap(4.0)?                       // 1区画の行と行の間（先頭行の前には付かない）
    .orphan(2)                            // 段落の頭を区画末に2行未満で置かない
    .widow(2)                             // 段落の尾を区画頭に2行未満で置かない
    .build()?;

for region in layout.flow(&plan)?.regions() {
    // region.lines() が layout.lines() への添え字範囲
    let _ = (region.lines(), region.block_extent(), region.offered());
}
# Ok(())
# }
```

**「詰めるだけ」との違い。
** 入らなくなるまで詰めるのは走査であって、走査では何も買えません。
区画末に残された段落の頭（orphan）と、次の区画頭に取り残された段落の尾（widow）は、**その前の区画をあえて短く**することでしか避けられず、それは全体を見た探索です。
`flow` は inline 軸の行分割と同じ形の最短経路探索でそれを行います。

改ページ・改段は `flow_breaking_before` で呼び出し側が指定します。
区画数を `count` で打ち切ると、入らなかった行は黙って落ちるのではなく `layout.regions-exhausted` として報告され、`Flow::placed` がどこまで置けたかを返します。
1行より低い区画も行は必ず置かれ（ADR 0010）、`layout.region-overfull` が出ます。
`LayoutOptions::for_pages` で組んだレイアウトは、行を各ページへ割り当て済みです。
`flow` は、ページを持つレイアウトを `option.page-format` で拒否します。

[`LayoutOptions::for_pages`](guide.md#compose-pages) · [`TextLayout::flow`](adr/0034-the-block-axis-is-a-search-with-no-specification.md)

## そのレイアウトを1ファイルで渡す（再現バンドル）

組版結果に納得がいかないとき、条件を文章で書き写すのではなく**そのまま渡せます**。
`jlreq::replay::write` は `Document`・`LayoutOptions`・登録済み書体の**同一性**を `jlreq.replay/1` という1つのテキストファイルにまとめ、`jlreq::replay::read` が読み戻し、
`Bundle::replay` が同じレイアウトをもう一度組みます。

```rust,no_run
# use std::error::Error;
use jlreq::{DocumentBuilder, FontLibrary, FontSize, LayoutOptions, LineExtent, replay};

# fn main() -> Result<(), Box<dyn Error>> {
# let mut fonts = FontLibrary::new();
# fonts.register_font(std::fs::read("font.ttf")?)?;
let builder = DocumentBuilder::new("本当ですか？そうです。");
let document = builder.build()?;
let options = LayoutOptions::new(LineExtent::try_new(160.0)?, FontSize::try_new(16.0)?);

// 1ファイルに書き出す（そのままIssueに貼れます）
let bundle = replay::write(&document, &options, &fonts);
assert_eq!(bundle.lines().next(), Some(replay::FORMAT));

// 読み戻して、同じ書体が揃っているかを確かめてから組み直す
let read = replay::read(&bundle)?;
assert!(read.matches_fonts(&fonts));
let layout = read.replay(&fonts)?;
# let _ = layout;
# Ok(())
# }
```

### 最小の再現まで縮める

バンドルは**再現可能**にはしますが、**小さく**はしません。
Issue に付いてくるのは1章分で、
おかしいのはその中の1文、スタイルは40項目のうち2つだけが効いている、という状態です。

`cargo fuzz tmin` はバイト列を縮めるので、構造を持つ文書には向きません（読めなくなったバンドルは何も語らない）。
`jlreq::replay::shrink` は**文書として**縮めます — 構造を落とす、
span を落とす、本文を削って全範囲をずらす、効いていない政策回答を既定値に戻す。
「まだ興味深いか」は呼び出し側の述語です。

```rust,no_run
# use std::error::Error;
# use jlreq::{FontLibrary, replay};
# fn main() -> Result<(), Box<dyn Error>> {
# let mut fonts = FontLibrary::new();
# fonts.register_font(std::fs::read("font.ttf")?)?;
# let bundle = replay::read(&std::fs::read_to_string("report.replay")?)?;
// 報告された性質 — 例えば「まだ行が溢れる」
let wanted = |held: &replay::Bundle| {
    held.replay(&fonts).is_ok_and(|layout| {
        layout.diagnostics().iter().any(|d| d.code() == "layout.overfull")
    })
};

let shrunk = replay::shrink(&bundle, wanted);
println!("{} 候補中 {} 件採用", shrunk.tried(), shrunk.kept());
std::fs::write("minimal.replay", replay::write(
    shrunk.bundle().document(), shrunk.bundle().options(), &fonts))?;
# Ok(())
# }
```

候補はすべて `DocumentBuilder` を通して作るので、ビルダーが拒否する文書は**候補になりません**。
返ってくるのは必ず、そのまま書き出して渡せるバンドルです。

**フォントのバイト列は入りません。
** 多くの書体は再配布できず、埋め込んだバンドルはまさに必要なときに渡せなくなるからです。
Instead, the bundle records face identity, registration order, primary and fallback priority, selected variation axes, and synthetic styling.
`Bundle::matches_fonts` checks that complete state, including an empty library; `Bundle::mismatched_faces` explains differences against captured faces.
A different library may still be replayed deliberately, but its output is not claimed to reproduce the captured layout.

`TextLayout` 自体も入りません。
バンドルが持つもの全部の関数なので、二重に持たせないためです（ADR 0019）。
幾何量は呼び出し側が渡した小数ではなく、クレートが実際に保持している 26.6 の整数で書かれます。
丸めた再現は別のレイアウトの再現だからです。
組版ポリシーは `spec/derived/questions.tsv` が定める問いと答えの名前でそのまま書かれます。

## なぜこうなったかを調べる

診断は「注目すべきことが起きた」と述べます。
**なぜそうなったか**は判断トレースが答えます。
`DocumentTrace` を渡すと、段落の切り出し、書記素からシェーピングrunへのまとめ方、**どの書記素をどの書体が覆ったか（そして何番目の候補だったか）**、
コアに渡った分割機会の数、そしてコア自身の判断（行分割探索・約物空き・調整ラダー・配置）が、1判断1行で1本の流れに並びます。

```rust no_run
use jlreq::core::trace::Categories as CoreCategories;
use jlreq::trace::{Categories, DocumentTrace, Fact};
use jlreq::{FontLibrary, FontSize, LayoutEngine, LayoutOptions, LineExtent};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let font_path = std::env::args()
        .nth(1)
        .ok_or("フォントファイルを指定してください")?;
    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(font_path)?)?;
    let mut engine = LayoutEngine::new();
    let text = "日本語の組版、その理由。";
    let options = LayoutOptions::new(LineExtent::try_new(240.0)?, FontSize::try_new(16.0)?);

    // すべて記録して、1判断1行で読む。
    let mut trace = DocumentTrace::new();
    let layout = engine
        .traced(&mut trace)
        .layout(text, &fonts, options.clone())?;
    let _ = layout.lines().len();
    print!("{trace}");

    // 1つの問いに絞ることもできます。
    // これは書体の選定だけを記録します。
    let mut faces = DocumentTrace::with_categories(Categories::FACES, CoreCategories::NONE);
    engine.traced(&mut faces).layout(text, &fonts, options)?;
    for event in faces.events() {
        if let Fact::FaceChosen { family, position, .. } = event.fact() {
            println!("{:?} は {family:?}（候補 {position} 番目）", &text[event.site().bytes()]);
        }
    }
    Ok(())
}
```

`traced` が返す `TracedLayoutEngine` は、`LayoutEngine` と同一の本体を通ります。
記録は実行時の選択であって 2本目のコード経路ではないので、トレースが説明するのは記録していない呼び出しが行ったことそのものです。
エラーになった場合もトレースは残ります — 拒否された段落の理由こそ最も必要だからです。

読み方と語彙は [`design/tracing.md`](design/tracing.md)、
レイアウトが自己整合しているかを機械的に確かめる不変条件ハーネスは [`design/invariants.md`](design/invariants.md)、
このチャネルを結果や診断と分けた理由は [ADR-0028](adr/0028-the-trace-is-not-a-diagnostic.md) にあります。
動く例は [`crates/jlreq/examples/explain.rs`](../crates/jlreq/examples/explain.rs) です。

## 決定論の境界

明示的なフォントbytes、face index、本文、オプションが同じなら、対応OS間で26.6結果は bit単位で同一です。
`system-fonts` による探索はOSのフォント集合とFontiqueの結果に依存するため、この保証の外です。
ただし登録時に選ばれたbytes、face index、既定軸、
合成状態は `FontResource` にコピーされ、その完成レイアウトだけで同じ外観を再現できます。
キャッシュの有無、`layout` と再利用可能な `LayoutEngine` の違いは結果に影響しません。

`jlreq-core` は引き続き依存なしの `no_std + alloc` 固定小数組版層です。
既にシェーピング済みのclusterを持つ実装だけが直接利用し、通常のアプリケーションは高水準の `jlreq` APIを利用してください。

エラーコードは [`error-codes.md`](error-codes.md)、公開名は [`public-api.toml`](public-api.toml)、設計上の境界は [`design/api-spine.md`](design/api-spine.md) に固定されています。
実行可能なサンプルは [`crates/jlreq/examples/`](../crates/jlreq/examples/) にあります。
