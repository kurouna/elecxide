//! 絵の中の参照の深さ。描く側は再帰でたどるので、終わらないものと深いものは、開く前に断る。

use std::fmt::Write;
use std::time::{Duration, Instant};

use constants::preview::{MAX_DRAWING_ELEMENTS, MAX_DRAWING_LEVELS};
use document::Picture;
use proptest::prelude::*;

const SHAPE: &str = "<path d='M0 0h8v8'/>";

fn is_read(body: &str) -> bool {
    Picture::read(format!("<svg width='8' height='8'>{body}</svg>").as_bytes()).is_some()
}

/// `a` `b` `c` を順に指す輪。`link` の `@` が、次の名前になる。
fn ring(open: &str, close: &str, link: &str) -> String {
    let part = |(name, next)| format!("<{open} id='{name}'>{}</{close}>", link.replace('@', next));
    [("a", "b"), ("b", "c"), ("c", "a")].map(part).concat() + &link.replace('@', "a")
}

/// どれも、小さなファイルで編集器ごと落とすか、終わらなくする。
#[test]
fn a_drawing_that_never_ends_is_refused() {
    let path = |rest: &str| format!("<path d='M0 0h8v8' {rest}/>");
    let mut rings = vec![
        ring("g", "g", "<use href='#@'/>"),
        ring("g", "g", "<use xlink:href='#@'/>"),
        ring("mask", "mask", "<g mask='url(#@)'/>"),
        ring("clipPath", "clipPath", &path("clip-path='url(#@)'")),
        ring("filter", "filter", "<g filter='blur(2px) url(#@)'/>"),
        ring("pattern", "pattern", &path("fill='url(#@) red'")),
        ring("pattern", "pattern", &path("stroke='url(#@)'")),
        ring("marker", "marker", &path("marker-start='url(#@)'")),
        ring("marker", "marker", &path("marker-mid='url(#@)'")),
        ring("marker", "marker", &path("style='marker: url(#@)'")),
        // 参照の書き方
        ring("mask", "mask", &path("mask=\"url( '#@' )\"")),
        ring("mask", "mask", &path("mask='url(\"#@\")'")),
        ring("mask", "mask", &path("mask='url(&#35;@)'")),
        ring("mask", "mask", &path("mask='&#x75;rl(&quot;#@&quot;)'")),
        ring("mask", "mask", &path("style='fill:red;mask:url(#@)'")),
        ring("mask", "mask", &path("style='mask/**/:/*;x:*/url(#@) !important'")),
        ring("pattern", "pattern", &path("style='fill:/*;mask:*/url(#@)'")),
    ];
    let two = |name: &str, other: &str| {
        format!(
            "<mask id='a'>{}</mask><{other} id='b'>{}</{other}>{}",
            path(&format!("{name}='url(#b)'")),
            path("mask='url(#a)'"),
            path("mask='url(#a)'"),
        )
    };
    rings.extend([two("fill", "pattern"), two("clip-path", "clipPath"), two("marker-end", "marker")]);
    let shape = SHAPE;
    rings.extend([
        // 外側の要素から受け継ぐもの
        format!("<g fill='url(#a)'><pattern id='a'>{shape}</pattern>{shape}</g>"),
        format!("<g style='stroke:url(#a)'><g><pattern id='a'><g>{shape}</g></pattern></g>{shape}</g>"),
        "<g fill='url(#a)'><pattern id='a'><use href='#x'/></pattern></g><path id='x'/>".into(),
        // 名指しで受け継ぐもの
        format!(
            "<mask id='a'><g mask='url(#b)'><g mask='inherit'>{shape}</g></g></mask>\
             <g mask='url(#a)'><mask id='b' mask='inherit'/></g>"
        ),
        // 図形そのものは繰り返さず、引き継ぐ値を探す所だけが終わらない
        "<pattern id='a' href='#b'/><pattern id='b' href='#c'/><pattern id='c' href='#b'/>".into(),
        // 印の中の印は描く側が止める。印の外からも使われる線では、止まることを確かめられない
        "<marker id='a'><path id='x' marker-end='url(#a)'/><path fill='url(#p)'/></marker>\
         <pattern id='p'><use href='#x'/></pattern>"
            .into(),
        "<g id='a'><use href='#a'/></g>".into(),
    ]);
    for body in rings {
        assert!(!is_read(&body), "{body}");
    }
}

/// `<style>` の規則は、当たるかもしれない要素のどれにも当たるものとして数える。
#[test]
fn rules_in_a_style_are_followed() {
    let masks = |css: &str| {
        let style = format!("<style>{css}</style>");
        let mask =
            |id: &str, next: &str| format!("<mask id='{id}'><path class='x {next}' id='p{next}'/></mask>");
        style + &mask("a", "b") + &mask("b", "c") + &mask("c", "a")
    };
    for css in [
        ".a{mask:url(#a)} .b{mask:url(#b)} .c{mask:url(#c)}",
        "#pa{mask:url(#a)}#pb{mask:url(#b)}#pc{mask:url('#c')}",
        "path.a,path.b{mask:url(#a)}path.b{mask:url(#b)}mask > .c:first-child{mask:url(#c)}",
        "path{mask:url(#b)}",
        "*{mask:url(#b)}",
        "mask [id]{mask:url(#b)}",
        "/* it's */ path{mask:url(#b)}",
        "/* } */ path{mask:url(#b)}",
        ".q{font-family:'}'} path{mask:url(#b)}",
        ".q{a:f(})} path{mask:url(#b)}",
        "@import 'x'; path{mask:url(#b)}",
        "@media print{.q{fill:red}} path{mask:url(#b)}",
        "mask &gt; path{mask:url(#b)}",
        "<![CDATA[ mask > path{mask:url(#b)} ]]>",
        "path{mask:url(#b)",
        ".q{fill:red}<!-- x -->path{mask:url(#b)}",
    ] {
        assert!(!is_read(&masks(css)), "{css}");
    }
    for css in [".z{mask:url(#a)}", "rect{mask:url(#a)}", "#z,.y .z{mask:url(#a)}", ".a{fill:red}"] {
        assert!(is_read(&masks(css)), "{css}");
    }
    let prefixed = "<s:style type='text/css'>path{fill:url(#a)}</s:style><pattern id='a'><path/></pattern>";
    assert!(!is_read(prefixed));
}

/// よくある書き方。どれも、終わらないように見えてはいけない。
#[test]
fn ordinary_drawings_are_read() {
    // mermaid の出すもの
    let mermaid = "<style>#m{font-family:\"trebuchet ms\",sans-serif;fill:#333;}\
        @keyframes edge{from{stroke-dashoffset:0;}}#m .marker{fill:#333;stroke:inherit}\
        #m [data-look=\"neo\"].node rect{stroke:url(#grad);filter:drop-shadow(1px 2px 2px red) url(#shadow);}\
        #m .edge-pattern{stroke-dasharray:3;} #m p{margin:0} :root{--font:\"x\"}</style>\
        <g><marker id='end' class='marker'><path d='M0 0' class='arrowMarkerPath'/></marker>\
        <g class='edgePaths'><path marker-end='url(#end)'/><path marker-end='url(#end)'/></g>\
        <g class='node' data-look='neo'><rect/></g>\
        <defs><filter id='shadow'><feDropShadow/></filter></defs>\
        <linearGradient id='grad'><stop/></linearGradient></g>";
    let shared = "<symbol id='s'><path/><path/></symbol>".to_owned() + &"<use href='#s'/>".repeat(5000);
    for body in [
        mermaid,
        &shared,
        // 切り抜く形を、切り抜かれるものの中に書く
        "<g clip-path='url(#c)'><clipPath id='c'><rect/></clipPath><rect/></g>",
        "<g mask='url(#m)' filter='url(#f)'><mask id='m'><rect/></mask><filter id='f'><feBlend/></filter></g>",
        "<g fill='url(#g)'><linearGradient id='g' href='#h'><stop/></linearGradient><rect/></g>\
         <linearGradient id='h'><stop/></linearGradient>",
        // 描く側がたどらない参照
        "<g id='top'><a href='#top'><text>up</text></a><animate href='#top'/></g>",
        "<g id='t' data-x='url(#t)'><title id='u'>url(#t)</title><rect cursor='url(#t)'/></g>",
        "<text style='shape-inside:url(#r);fill:red'><tspan>x</tspan></text><rect id='r'/>",
        "<path id='l'/><text><textPath href='#l'>x</textPath></text>",
        "<use href='#missing'/><rect fill='url(#missing)'/>",
        // 矢印の中の線にも、同じ矢印の規則が当たる。描く側が 1 つで止める
        "<style>path{marker-end:url(#a)}</style><marker id='a'><path/></marker><path/>",
        "<g marker-end='url(#a)'><marker id='a'><path/></marker><path/></g>",
    ] {
        assert!(is_read(body), "{body}");
    }
    let svg = "<svg id='x' width='1' height='1' fill='none'><g id='y' mask='none'/></svg>";
    assert!(Picture::read(svg.as_bytes()).is_some());
}

/// 入れ子が浅くても、参照の先まで続ければ深い。
#[test]
fn a_chain_is_as_deep_as_what_it_reaches() {
    // 1 段は、`mask` とその中の `g`、合わせて 200 個の入れ子
    let chain = |n: usize| {
        let (open, close) = ("<g>".repeat(198), "</g>".repeat(198));
        let mut body = String::new();
        for i in 0..n {
            let next = i + 1;
            _ = write!(body, "<mask id='a{i}'>{open}<path mask='url(#a{next})'/>{close}</mask>");
        }
        body + "<path mask='url(#a0)'/>"
    };
    let most = MAX_DRAWING_LEVELS / 200;
    assert!(is_read(&chain(most - 1)));
    assert!(!is_read(&chain(most + 1)));
}

/// 2 つずつ指すものを重ねると、数 KB で何 GB にもなる。
#[test]
fn a_drawing_that_multiplies_is_refused() {
    let doubled = |n: usize| {
        let mut body = String::new();
        for i in 0..n {
            let path = format!("<path mask='url(#a{})'/>", i + 1);
            _ = write!(body, "<mask id='a{i}'>{path}{path}</mask>");
        }
        body + "<path mask='url(#a0)'/>"
    };
    assert!(is_read(&doubled(8)) && !is_read(&doubled(20)) && !is_read(&doubled(200)));
    assert!(is_read(&"<g/>".repeat(MAX_DRAWING_ELEMENTS / 10)));
}

/// 大きなファイルの中身がどう書かれていても、大きさに比例した時間で済む。
#[test]
fn large_drawings_are_counted_in_linear_time() {
    let start = Instant::now();
    let n = 50_000;
    let numbered = |f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<String>();
    is_read(&numbered(&|i| format!("<g id='a{i}'><use href='#a{}'/></g>", i + 1)));
    is_read(&format!(
        "<style>{}</style>{}",
        numbered(&|i| format!(".x{{fill:url(#a{i})}}")),
        "<path class='x'/>".repeat(n)
    ));
    let many = numbered(&|i| format!("fill:url(#a{i});"));
    is_read(&format!("<style>.x{{{many}}}</style>{}", "<g class='x'/>".repeat(n)));
    is_read(&format!("<style>{}.x{{{many}}}</style>", ".x,".repeat(n)));
    is_read(&("<g id='a'/><use href='#a'/>".repeat(n)));
    is_read(&format!("<path style='{}'/>", "url(".repeat(n * 10)));
    is_read(&format!("<style>{}</style>", "/*'(".repeat(n * 10)));
    let nested = numbered(&|i| if i < 200 { format!("<g fill='url(#a{i})'>") } else { "<path/>".into() });
    is_read(&(nested + &"</g>".repeat(200)));
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}

proptest! {
    /// 参照をでたらめにつないでも、輪があることと断ることが一致する。
    #[test]
    fn every_ring_is_found(links in prop::collection::vec((0usize..8, 0usize..8, 0usize..4), 0..12)) {
        let mut inside = vec![String::new(); 8];
        for &(from, to, way) in &links {
            inside[from] += &match way {
                0 => format!("<use href='#a{to}'/>"),
                1 => format!("<path fill='url(#a{to})'/>"),
                2 => format!("<path style='mask:url(#a{to})'/>"),
                _ => format!("<path class='c{to}'/>"),
            };
        }
        let rules: String = (0..8).map(|i| format!(".c{i}{{clip-path:url(#a{i})}}")).collect();
        let parts = inside.iter().enumerate().map(|(i, inside)| format!("<g id='a{i}'>{inside}</g>"));
        let body = format!("<style>{rules}</style>{}", parts.collect::<String>());
        let mut reach = [[false; 8]; 8];
        links.iter().for_each(|&(from, to, _)| reach[from][to] = true);
        for via in 0..8 {
            for from in 0..8 {
                for to in 0..8 {
                    reach[from][to] |= reach[from][via] && reach[via][to];
                }
            }
        }
        prop_assert_eq!(is_read(&body), !(0..8).any(|i| reach[i][i]), "{}", body);
    }

    #[test]
    fn nothing_breaks_counting(
        css in "(\\.a|path|#b|\\*|\\{|\\}|;|:|,| |mask|fill|inherit|url\\(#a\\)|url\\(|'|\"|/\\*|\\*/|\\(|\\)|&amp;|&#39;|&|@media|\\[|日){0,30}",
    ) {
        let quoted = css.replace('"', "&quot;");
        is_read(&format!("<style>{css}</style><g id='a' style=\"{quoted}\" class='a' fill=\"{quoted}\"><path/></g>"));
    }
}
