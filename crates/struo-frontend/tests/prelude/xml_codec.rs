use super::*;
use std::fmt::Write;

fn decode(xml: &str) -> Result<String, String> {
    eval_prelude_source_to_repr(format!(
        "result = repr(xml_decode({}))",
        serde_json::to_string(xml).unwrap()
    ))
}

#[test]
fn xml_codec_accepts_ascii_compatible_declarations_only_for_ascii_source() {
    let expected = decode("<r a='ascii'>&#233;</r>").unwrap();
    for encoding in [
        "US-ASCII",
        "ISO-8859-1",
        "iso-8859-1",
        "latin1",
        "windows-1252",
    ] {
        let prefix = format!("<?xml version='1.0' encoding='{encoding}'?>");
        assert_eq!(
            decode(&format!("{prefix}<r a='ascii'>&#233;</r>")).unwrap(),
            expected
        );
        for content in [
            "<r>é</r>",
            "<r a='é'/>",
            "<!--é--><r/>",
            "<r><![CDATA[é]]></r>",
        ] {
            assert!(
                decode(&format!("{prefix}{content}")).is_err(),
                "{encoding}: {content}"
            );
        }
        assert!(decode(&format!("\u{feff}{prefix}<r/>")).is_err());
    }
    for encoding in ["UTF-16", "UTF-32", "ISO-2022-JP", "unknown"] {
        assert!(decode(&format!("<?xml version='1.0' encoding='{encoding}'?><r/>")).is_err());
    }
    assert_eq!(
        decode("<?xml version='1.0' encoding='UTF-8'?><r>é</r>").unwrap(),
        decode("<r>é</r>").unwrap()
    );
}

#[test]
fn xml_codec_optionally_preserves_only_immediate_comments_in_order() {
    let xml = "<!--outside-before--><r fake='&lt;!--attribute-->'><!--first-->&lt;!--text--><![CDATA[<!--cdata-->]]><child><!--nested--></child><!--second--><empty/><!--third &amp;&#10;--></r><!--outside-after-->";
    let source = format!(
        r#"
def assert_eq(actual, expected):
    if actual != expected:
        fail(repr(actual))
source = {}
node = xml_decode(source, preserve_comments = True)
assert_eq(node["comments"], ["first", "second", "third &amp;&#10;"])
assert_eq(node["children"][0]["comments"], ["nested"])
assert_eq(node["children"][1]["comments"], [])
assert_eq(node["text"], "<!--text--><!--cdata-->")
assert_eq(node["attributes"], {{"fake": "<!--attribute-->"}})
plain = xml_decode(source)
assert_eq(plain, xml_decode(source, preserve_comments = False))
assert_eq(sorted(plain.keys()), ["attributes", "children", "name", "text"])
assert_eq(sorted(plain["children"][0].keys()), ["attributes", "children", "name", "text"])
result = "ok"
"#,
        serde_json::to_string(xml).unwrap()
    );
    assert_eq!(eval_prelude_source_to_repr(source).unwrap(), "ok");
}

#[test]
fn xml_codec_preserved_comments_normalize_newlines_and_share_content_budget() {
    let source = r#"
node = xml_decode("<r><!--a\r\nb\rc\nd\te--><!--&#10;--></r>", preserve_comments = True)
def check():
    if node["comments"] != ["a\nb\nc\nd\te", "&#10;"]:
        fail(repr(node))
check()
result = "ok"
"#;
    assert_eq!(
        eval_prelude_source_to_repr(source.to_string()).unwrap(),
        "ok"
    );
    let preserved = |xml: &str| {
        eval_prelude_source_to_repr(format!(
            "result = repr(xml_decode({}, preserve_comments = True))",
            serde_json::to_string(xml).unwrap()
        ))
    };
    let content = "x".repeat(2 * 1024 * 1024 - 2);
    preserved(&format!("<r a='a'><!--{content}--><child>b</child></r>")).unwrap();
    assert!(preserved(&format!("<r a='a'><!--{content}--><child>bc</child></r>")).is_err());
    decode(&format!("<r a='a'><!--{content}--><child>bc</child></r>")).unwrap();
    let comment = "x".repeat(2 * 1024 * 1024 + 1);
    assert!(preserved(&format!("<r><!--{comment}--></r>")).is_err());
    preserved(&format!("<!--{comment}--><r/>")).unwrap();
    assert!(preserved(&format!("<r><!--{}--></r>", "x".repeat(4 * 1024 * 1024))).is_err());
}

#[test]
fn xml_codec_preserves_qualified_names_immediate_text_and_order() {
    let xml = "<?xml version='1.0' encoding='UTF-8'?><root xmlns='urn:root' xmlns:p='urn:p' p:a='&quot;&#65;' plain=' x\t y '> before &amp;<![CDATA[<raw>]]><p:child>inside</p:child> after &#x1F600;<empty/></root>";
    let source = format!(
        r#"
def assert_eq(actual, expected):
    if actual != expected:
        fail(repr(actual))
node = xml_decode({})
assert_eq(node["name"], "root")
assert_eq(node["text"], " before &<raw> after 😀")
assert_eq(node["attributes"], {{"xmlns": "urn:root", "xmlns:p": "urn:p", "p:a": "\"A", "plain": " x  y "}})
assert_eq(node["children"], [{{"name": "p:child", "attributes": {{}}, "text": "inside", "children": []}}, {{"name": "empty", "attributes": {{}}, "text": "", "children": []}}])
result = "ok"
"#,
        serde_json::to_string(xml).unwrap()
    );
    assert_eq!(eval_prelude_source_to_repr(source).unwrap(), "ok");
    assert!(decode(
        "\u{feff}<!--before--><?note value?><r>\r\n\t &lt;&gt;&apos;&quot;&#13;</r><!--after-->"
    )
    .is_ok());
    let source = r#"
result = xml_decode("<r xmlns:p='urn:outer'><p:c xmlns:p='urn:inner'/><p:c/><c xmlns=''/></r>")["children"][1]["name"]
"#;
    assert_eq!(
        eval_prelude_source_to_repr(source.to_string()).unwrap(),
        "p:c"
    );
}

#[test]
fn xml_codec_normalizes_literal_whitespace_but_not_character_references() {
    let xml = "<r literal='a\r\nb\rc\nd\te' referenced='a&#13;&#10;b&#13;c&#10;d&#9;e'>a\r\nb\rc\nd\te|&#13;&#10;&#9;<![CDATA[|a\r\nb\rc\nd\te]]><child/>tail</r>";
    let source = format!(
        r#"
def assert_eq(actual, expected):
    if actual != expected:
        fail(repr(actual))
node = xml_decode({})
assert_eq(node["attributes"]["literal"], "a b c d e")
assert_eq(node["attributes"]["referenced"], "a\r\nb\rc\nd\te")
assert_eq(node["text"], "a\nb\nc\nd\te|\r\n\t|a\nb\nc\nd\tetail")
result = "ok"
"#,
        serde_json::to_string(xml).unwrap()
    );
    assert_eq!(eval_prelude_source_to_repr(source).unwrap(), "ok");
}

#[test]
fn xml_codec_rejects_unsafe_or_malformed_documents() {
    for xml in [
        "",
        " ",
        "<r>",
        "<r></x>",
        "<r/><s/>",
        "text<r/>",
        "<r/>text",
        "<r>&unknown;</r>",
        "<r>&nbsp;</r>",
        "<r>&amp</r>",
        "<r a='&unknown;'/>",
        "<r a='&nbsp;'/>",
        "<r a='unterminated>",
        "<r><![CDATA[unfinished</r>",
        "<r><!--unfinished</r>",
        "<r></r",
        "<!DOCTYPE r><r/>",
        "<!DOCTYPE r [<!ENTITY x 'value'>]><r>&x;</r>",
        "<!DOCTYPE r SYSTEM 'https://example.invalid/entity'><r/>",
        "<!ENTITY x SYSTEM 'file:///unavailable'><r/>",
        "<r a='1' a='2'/>",
        "<r a='<'/>",
        "<r>]]></r>",
        "<r><!--bad--comment--></r>",
        "<r>&#0;</r>",
        "<r>&#xD800;</r>",
        "<r>\u{1}</r>",
        "<1invalid/>",
        "<r p:a='x'/>",
        "<p:r/>",
        "<r xmlns:p='urn:p' xmlns:q='urn:p' p:a='1' q:a='2'/>",
        "<r xmlns:p='urn:&#112;'/>",
        "<r xmlns:p='urn:\tp'/>",
        "<r xmlns:p='urn:\np'/>",
        "<r xmlns:p='urn:\r\np'/>",
        "<r xmlns:p=''/>",
        "<r xmlns='http://www.w3.org/XML/1998/namespace'/>",
        "<r xmlns:p='urn:p' xmlns:p='urn:q'/>",
        "<xmlns:r/>",
        "<r xmlns:xml='urn:wrong'/>",
        "<r xmlns:p='urn:p'><p:a:b/></r>",
        "<?xml version='1.1'?><r/>",
        "<?xml version='1.0' encoding='UTF-16'?><r/>",
        "<?xml version='1.0' encoding='ISO-8859-1'?><r>é</r>",
        "<r/><?xml version='1.0'?>",
        " <?xml version='1.0'?><r/>",
        "<?xml version='1.0' bogus='x'?><r/>",
        "<?XML version='1.0'?><r/>",
    ] {
        let error = decode(xml).expect_err(xml);
        assert!(error.contains("xml_decode"), "{xml:?}: {error}");
    }
}

#[test]
fn xml_codec_requires_whitespace_between_attributes() {
    for xml in [
        "<r a='1'b='2'/>",
        "<r a=\"1\"b='2'></r>",
        "<?xml version='1.0'encoding='UTF-8'?><r/>",
        "<?xml version='1.0' encoding='UTF-8'standalone='yes'?><r/>",
    ] {
        assert!(decode(xml).is_err(), "accepted {xml}");
    }
    for xml in [
        "<r a='1' b='2'/>",
        "<r a = '1'\tb = \"2\"\r\nc='3' ></r>",
        "<r a=\"a'b\" b='a\"b'/>",
        "<?xml version='1.0'\tencoding='UTF-8'\r\nstandalone='yes'?><r/>",
    ] {
        decode(xml).unwrap_or_else(|error| panic!("rejected {xml}: {error}"));
    }
}

#[test]
fn xml_codec_bounds_cumulative_expanded_attribute_name_work() {
    let uri = "x".repeat(1024 * 1024);
    let mut attributes = String::new();
    for index in 0..100_000 {
        write!(attributes, " p:a{index}=''").unwrap();
    }
    let source = format!("<r xmlns:p='{uri}'{attributes}/>");
    assert!(source.len() < 4 * 1024 * 1024);
    let error = decode(&source).unwrap_err();
    assert!(
        error.contains("expanded-name work exceeds 16 MiB"),
        "{error}"
    );

    let mut attributes = String::new();
    for index in 0..8 {
        write!(attributes, " p:a{index}=''").unwrap();
    }
    let source = format!("<r xmlns:p='{uri}'><a{attributes}/><b{attributes}/></r>");
    let error = decode(&source).unwrap_err();
    assert!(
        error.contains("expanded-name work exceeds 16 MiB"),
        "{error}"
    );
    decode(&format!("<r xmlns:p='{uri}'><a{attributes}/></r>")).unwrap();
}

#[test]
fn xml_codec_enforces_source_depth_node_and_content_budgets() {
    assert!(decode(&format!("<r>{}</r>", "x".repeat(4 * 1024 * 1024))).is_err());
    assert!(decode(&format!("{}{}", "<r>".repeat(64), "</r>".repeat(64))).is_ok());
    assert!(decode(&format!("{}{}", "<r>".repeat(65), "</r>".repeat(65))).is_err());
    assert!(decode(&format!("<r>{}</r>", "<c/>".repeat(32_767))).is_ok());
    assert!(decode(&format!("<r>{}</r>", "<c/>".repeat(32_768))).is_err());
    assert!(decode(&format!("<r>{}</r>", "x".repeat(2 * 1024 * 1024))).is_ok());
    assert!(decode(&format!("<r>{}</r>", "x".repeat(2 * 1024 * 1024 + 1))).is_err());
    assert!(decode(&format!("<r a='{}'>x</r>", "x".repeat(2 * 1024 * 1024))).is_err());
    assert!(decode(&format!("<r a='{}'/>", "&#65;".repeat(400_000))).is_ok());
    let mut namespaces = String::new();
    for index in 0..129 {
        write!(namespaces, " xmlns:n{index}='urn:{index}'").unwrap();
    }
    assert!(decode(&format!("<r{namespaces}/>")).is_err());
}
