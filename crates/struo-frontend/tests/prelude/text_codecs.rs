use super::*;

#[test]
fn text_codecs_preserve_url_and_unicode_semantics() {
    let source = r#"
def assert_eq(actual, expected):
    if actual != expected:
        fail(repr(actual) + " != " + repr(expected))
decoded = percent_decode("feature%2Fx+%C3%A9%252F")
assert_eq(decoded, "feature/x+é%2F")
assert_eq(percent_decode("bad%2Z%"), "bad%2Z%")
assert_eq(unicode_normalize("e\u0301"), "é")
assert_eq(unicode_normalize("é", form = "NFD"), "e\u0301")
assert_eq(unicode_normalize("①", form = "NFC"), "①")
assert_eq(unicode_normalize("①", form = "NFKC"), "1")
assert_eq(content_digest("abc", "sha1"), "a9993e364706816aba3e25717850c26c9cd0d89d")
assert_eq(content_digest("abc", "sha256"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
assert_eq(content_digest("abc", "sha384"), "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7")
assert_eq(content_digest("abc", "sha512"), "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f")
assert_eq(content_digest("abc", "blake3"), "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85")
result = "ok"
"#;
    assert_eq!(
        eval_prelude_source_to_repr(source.to_string()).unwrap(),
        "ok"
    );
}

#[test]
fn text_codecs_reject_invalid_utf8_and_unknown_algorithms() {
    for expression in [
        "percent_decode(\"%FF\")",
        "unicode_normalize(\"x\", form = \"unknown\")",
        "content_digest(\"abc\", \"md5\")",
    ] {
        let error = eval_prelude_source_to_repr(format!("result = {expression}")).unwrap_err();
        assert!(!error.contains("not found"), "{error}");
    }
}
