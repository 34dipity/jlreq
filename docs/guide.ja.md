<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# `jlreq`の使い方

`jlreq`はUTF-8の本文とフォントのバイト列を受け取り、描画順のグリフと物理座標を`TextLayout`にまとめます。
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
`font_size_26_6()`はブロック軸方向の文字サイズを`BlockExtent`で返します。
`glyph.font_size_26_6().units()`は文字サイズを64倍した整数を返します。
`FontResource::synthesis`は合成した太さと傾きを示します。
合成を適用した後、`transform`で縦書きの回転や縦中横の座標変換を適用します。

`FontResource::metrics`はアセント、ディセント、小文字の高さ（`x_height()`）、大文字の高さ、下線の位置と太さをemに対する比率で表します。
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
異体字シーケンスを含む拡張書記素を丸ごと表示できる最初のフォントを使います。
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

段落全体が指定範囲に収まる場合だけ、`ParagraphStyle`を適用します。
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

### キャレットと選択範囲

`hit_test`は指定した点に最も近いキャレットの位置を`HitTest`で返します。
`caret_rect`には`hit.byte_offset()`と`hit.affinity()`を渡します。
`Affinity`は折り返し、改行、双方向テキストの境界でキャレットを置く側を決めます。

`next_visual_caret`と`prev_visual_caret`は表示順にキャレットを移します。
`caret_previous_line`と`caret_next_line`はインライン軸上の位置を保ちながら隣の行や列へ移します。
`next_grapheme_boundary`と`prev_grapheme_boundary`は結合文字や絵文字の途中で分割しないように書記素の境界を返します。

`word_range_at`は単語、`sentence_range_at`は文の範囲を返します。
日本語の単語の境界は辞書を使って求めます。
`GlyphPlacement::construct`が返す序数を`Document::construct`に渡すと、ルビなどの構造全体を取得できます。

`selection_rects`は表示順で連続する選択範囲ごとに矩形を返します。
`selection_rects_filled`は行末まで塗る場合に使います。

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

### エラーと診断

入力に誤りがある場合や資源の上限に達した場合は、`LayoutError`を返し、組版結果の一部が残ることはありません。
`code()`はエラーの識別子を返します。
`message()`は説明を、`range()`は原因となるバイト範囲を返します。
説明がなければ`message()`が、範囲がなければ`range()`が`None`を返します。
グリフの欠落、行のあふれ、段落末の孤立行、未知の書体名は`TextLayout::diagnostics`で確認できます。

[エラーコード一覧](error-codes.md)は、[組版エラー](error-codes.md#composition-errors)と[組版結果に伴う診断](error-codes.md#layout-diagnostics)を区別します。
[`diagnostics.rs`](../crates/jlreq/examples/diagnostics.rs)に診断を読む例があります。

## ページの組版

`LayoutOptions::for_pages`に`PageFormat`を渡すと、行と段の分割を同時に決められます。
ページごとの結果は`pages()`、見開きごとの結果は`spreads()`で取得します。
連続した本文を後からページや段に分ける場合は`TextLayout::flow`を使います。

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

`flow`は区画の境界を最短経路探索で決めます。
例えば、段落の最後の1行だけが後続の区画に残る場合は、手前の区画を短くすると孤立行を避けられます。

`flow_breaking_before`で改ページや改段の位置を指定します。
`count`で指定した区画数に本文が収まらなければ、`layout.regions-exhausted`を報告します。
配置できた範囲は`Flow::placed`で確認できます。
区画が1行よりも小さい場合も1行を配置し、`layout.region-overfull`を報告します。

[`LayoutOptions::for_pages`](guide.md#compose-pages)を使うと、組版時に各行がページに割り当てられます。
割り当て後に[`TextLayout::flow`](adr/0034-the-block-axis-is-a-search-with-no-specification.md)や`flow_breaking_before`を呼び出すと、`option.page-format`を返します。

### 組版条件の保存と再現

`jlreq::replay::write`は`Document`、`LayoutOptions`、登録した書体の識別情報を`jlreq.replay/1`形式のテキストにまとめます。
`jlreq::replay::read`で読み戻し、`Bundle::replay`で組版を再実行できます。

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

### 再現に必要な入力の絞り込み

`jlreq::replay::shrink`は呼び出し側が指定した条件を保ちながら文書を小さくします。
例えば、行のあふれを調べるには、組版後の診断に`layout.overfull`が残るかを判定します。
構造や範囲別の設定を除いたり、本文を削ってバイト範囲を調整したり、組版方針を既定値に戻したりして候補を作ります。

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

候補はすべて`DocumentBuilder`で構築します。
`DocumentBuilder`が拒否した文書は採用しません。
絞り込んだ文書も`replay::write`で保存できます。

再現用データにはフォントのバイト列を含めません。
書体の識別情報、登録順、主フォントとフォールバックの優先順、可変軸、合成状態を記録します。
`Bundle::matches_fonts`は空のフォントライブラリーも含めて登録状態を照合します。
違いは`Bundle::mismatched_faces`で確認できます。
別のフォントで再実行した場合は、元の組版結果との一致を保証できません。

再現時に`TextLayout`を再計算するため、組版結果の保存は不要です。
寸法は組版時に使った26.6固定小数点数の整数値で記録します。
組版方針は`spec/derived/questions.tsv`が定める問いと答えの名前で記録します。

## 低水準の組版

シェーピング済みのクラスタがある場合は`jlreq-core`を直接、または`jlreq::core`を通じて使えます。
UTF-8のバイト範囲、整数の送り幅、分割候補、行内構造を渡します。
`jlreq-core`は文字クラスと禁則を考慮し、字間を調整して行分割と配置を決めます。
外部クレートに依存せず、`no_std + alloc`環境で動作します。

[横組](../crates/jlreq-core/examples/minimal.rs)、[再利用](../crates/jlreq-core/examples/composer.rs)、[縦組](../crates/jlreq-core/examples/core_vertical.rs)の実行例があります。

### 判断を記録する

`DocumentTrace`を渡すと、段落の切り出し、書記素ごとの書体の選択、分割候補の数を記録できます。
組版時の行分割、約物のアキ、調整の順序、配置も判断ごとに1行ずつ記録できます。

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

`traced`が返す`TracedLayoutEngine`と`LayoutEngine`は同じ組版処理を使います。
エラーが起きた場合も、エラーまでの記録が残ります。

記録の読み方は[判断の記録](design/tracing.md)、組版結果の整合性は[不変条件の検査](design/invariants.md)に記載しています。
[ADR-0028](adr/0028-the-trace-is-not-a-diagnostic.md)は記録を組版結果や診断と分けた理由を説明しています。
実行例は[`explain.rs`](../crates/jlreq/examples/explain.rs)で確認できます。

### 結果が一致する条件

明示したフォントのバイト列、書体のインデックス、本文、設定が同じなら、対応するOS間で26.6固定小数点数の結果がビット単位で一致します。
`system-fonts`による探索はOSのフォント集合とFontiqueに依存します。
`FontResource`は登録時のバイト列、書体のインデックス、既定の軸値、合成状態を保持するため、探索を繰り返さずに描画できます。
キャッシュの有無や`LayoutEngine`の再利用は組版結果に影響しません。

## 適合性と開発

`jlreq-conformance`はNDJSON形式で要求と応答をやり取りします。
段落には`jlreq.conformance.paragraph/1`、文書には`jlreq.conformance.document/1`を使います。
両方式とも仕様の識別子は`jlreq-2020-08-11+unicode-17.0.0`です。
[通信仕様](design/conformance.md)と[4実装の比較結果](generated/conformance-summary.md)で検査範囲を確認できます。
JIS X 4051への完全な適合は表明していません。

[座標の回帰テスト](../crates/jlreq/tests/geometry.rs)は[報告済みの入力](https://github.com/34dipity/jlreq/issues/45)と組版エンジンを再利用した場合の結果を検査します。
ソースのルートで`just check`を実行すると、書式や設計上の制約を検査できます。
`just test`はワークスペースのテストと文書内のテストを実行します。
`just examples`は文書の用例を検査します。
`just package`は3クレートを個別に検査します。
公開前の受け入れ検査には`just release-check`を使います。
検査でクレートを公開する操作はありません。

[エラーコード一覧](error-codes.md)、[公開API](public-api.toml)、[APIの設計](design/api-spine.md)に各識別子の意味を記載しています。
[実行例](../crates/jlreq/examples/)と[英語版のガイド](guide.md)も参照できます。

## ライセンス

[`MIT`](../LICENSE-MIT)または[`Apache-2.0`](../LICENSE-APACHE)を選べます。
`reuse lint`で著作権とライセンスの表示を検査できます。
