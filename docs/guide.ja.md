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

物理座標の原点は最初の行の先頭です。
画面の右向きがx軸の正方向、下向きがy軸の正方向です。
行に沿う向きをインライン軸、行から行へ進む向きをブロック軸と呼びます。

`HorizontalTb`では文字が右へ進み、行が下へ進みます。
`VerticalRl`では文字が下へ進み、列が左へ進みます。
後の列ほど`x`は小さくなります。

`GlyphPlacement::origin`は横組でセルの左下、縦組でセルの右上を指します。
`draw_origin`は`origin`にシェーピング時のオフセットを加えた点です。
横組のベースラインを求めるには、セル下辺の座標に`FontMetrics::descent`と文字サイズの積を加えます。
`descent`はemに対する負の比率です。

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

セルの送り幅と隣のセルまでの距離は一致するとは限りません。
例えば、縦中横の2文字はインライン軸上で同じ位置を占めます。
四分アキの配分と縦中横の配置は[座標の仕様](design/geometry.md)で確認できます。

`jlreq::verify::inspect`は組版結果を検査し、違反を型付きのレポートで返します。
テスト、fuzz target、エディターから呼び出せます。
[`render_svg`](../crates/jlreq/examples/render_svg.rs)は、セルの境界を描き、ベースラインに文字を配置します。

### 描画に使う値

レンダラーは`draw_origin`を起点に、`font_size`と`variations`に従って字形を描きます。
`font_size_26_6`は文字サイズを64分の1単位の整数で返します。
`FontResource::synthesis`は合成した太さと傾きを示します。
合成を適用した後、`transform`で縦書きの回転や縦中横の座標変換を適用します。

`FontResource::metrics`はアセント、ディセント、xハイト、大文字の高さ、下線の位置と太さをemに対する比率で表します。
実効文字サイズを掛けると組版の単位に換算できます。

同じ連なりのグリフは軸値の配列を共有します。
グローバルな設定、システムフォントの既定値、範囲別の設定の順に同じタグの値を上書きします。
`Eq`と`Hash`は26.6固定小数点数に変換した軸値を使います。
OpenTypeタグは`0x20..=0x7e`の4バイトで、空白は末尾の埋め合わせだけに使えます。

### セル境界とインク境界

`GlyphPlacement::cell_bounds`、`TextLine::bounds`、`TextLayout::bounds`は組版セルの物理境界を表します。
空白の送り幅、ルビなどの注釈セル、空行のブロック軸方向の寸法も含みます。
字形に合わせてクリッピングや衝突判定を行う場合は、選んだ書体、文字サイズ、軸値、合成状態からレンダラーで輪郭の境界を求めます。

## 組版方針

`Style`は禁則の強さ、ぶら下げ、ルビのはみ出し、詰め伸ばしの優先順などを指定します。
既定値は`Style::jlreq_2020()`です。
用途に応じて`book_2020()`、`magazine_2020()`、`newspaper_2020()`、`jis_reading_2020()`も選べます。
`StyleBuilder`を使うと項目ごとに設定を上書きできます。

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

## フォント、フォールバック、縦書き、双方向テキスト

`FontLibrary::register_font`はフォントの`name`テーブルから書体名を読み取ります。
`SpanStyle::with_family`で登録名を指定できます。
書体名やスタイルを明示する場合は`register_face`を使います。

`set_fallback_order`でフォントの優先順を設定します。
異体字シーケンスを含む拡張書記素全体を表示できる最初のフォントを使います。
該当するフォントがなければ、本文の範囲を保持し、主フォントの`.notdef`を置いて`font.missing-glyph`を報告します。
未登録の書体名を指定すると`font.unknown-family`を報告します。

縦書きのラテン文字の回転や縦中横の位置も物理座標で表します。
行内の表示順は[Unicode Standard Annex #9](https://www.unicode.org/reports/tr9/tr9-51.html)に従います。

## 型付き文書と9種類の行内構造

`DocumentBuilder`はUTF-8のバイト範囲に`SpanStyle`を設定し、改行する位置、改行できる位置、改行を禁じる位置を指定できます。
`build`は呼び出した時点の内容を文書にコピーします。

モノルビは`mono_ruby`、熟語ルビは`jukugo_ruby`、グループルビは`group_ruby`で指定します。
親文字と読みの対応を明示する場合は`ruby`を使います。
`mono_ruby`と`jukugo_ruby`には親文字の書記素ごとに読みを渡します。

縦中横は`tate_chu_yoko`、圏点は`emphasis_dots`、割注は`warichu`、振分けは`furiwake`で指定します。
振分けは範囲内のクラスタを均等に配分します。
分割位置を指定する場合は範囲内に`mandatory_break`を置きます。

字取りは`jidori`、合印は`reference_mark`、添え字は`script`、数式は`formula`で指定します。
`jlreq`はルビ、圏点、合印、添え字の注釈文字列もシェーピングします。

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

`SpanStyle`で書体、文字サイズ、言語、OpenTypeの機能、可変軸を指定できます。
`TextRole`で小数点、位取り、文中や文末の区切り約物などの役割を指定します。
`Plain`を選ぶと役割を推測しません。
`MetricsFrame`で仮想ボディを全角、プロポーショナル、半角から選べます。

### 段落の設定

`ParagraphStyle`は指定範囲に完全に収まる段落にだけ適用します。
行長、そろえ、組版方針、字下げ、段落末の孤立行の扱い、タブの停止位置を変更できます。
文書全体の既定値は`LayoutOptions`の`with_first_line_indent`、`with_widow`、`with_tab_stops`で指定します。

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

### タブ組

`with_tab_width`でタブの間隔を一定にできます。
`TabStop`では停止位置と、開始、中央、終了、指定文字のいずれかのそろえ方を指定します。
小数点でそろえるには指定文字に小数点を選びます。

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
