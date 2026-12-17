use super::*;

const SAMPLE: &str = r#"
[PHP]
; comment line
memory_limit = 128M
memory_limit = 2048M
extension_dir = "C:/workbench/bin/php/php-8.3.36-1-nts-Win32-vs16-x64/ext"
extension=curl
extension=exif      ; Must be after mbstring as it depends on it
extension=php_gd2.dll
extension="C:\php\ext\php_xsl.dll"
;extension=ffi
zend_extension=opcache
;sendmail_path =
include_path = ".;c:\php\includes" ; quoted, with ';' inside
not a directive
[opcache]
opcache.enable=1
"#;

#[test]
fn values_quotes_and_comments() {
    let ini = parse(SAMPLE);
    assert_eq!(ini.get("memory_limit"), Some("2048M"));
    assert_eq!(
        ini.get("extension_dir"),
        Some("C:/workbench/bin/php/php-8.3.36-1-nts-Win32-vs16-x64/ext")
    );
    assert_eq!(ini.get("include_path"), Some(r".;c:\php\includes"));
    assert_eq!(ini.get("opcache.enable"), Some("1"));
    assert_eq!(ini.get("sendmail_path"), None);
    let commented: Vec<_> = ini
        .entries
        .iter()
        .filter(|e| !e.active)
        .map(|e| e.key.as_str())
        .collect();
    assert_eq!(commented, ["extension", "sendmail_path"]);
}

#[test]
fn extension_names() {
    let ini = parse(SAMPLE);
    assert_eq!(ini.extensions(), ["curl", "exif", "gd2", "xsl"]);
    assert_eq!(ini.zend_extensions(), ["opcache"]);
    assert_eq!(extension_name("php_opcache.dll"), "opcache");
    assert_eq!(extension_name("Msgpack"), "msgpack");
}
