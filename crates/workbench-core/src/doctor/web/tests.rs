use super::*;

#[test]
fn reads_the_names_of_the_hosts_file() {
    let t = "127.0.0.1       localhost\r\n127.0.0.1      a.test #laragon magic!\r\n# 127.0.0.1 commented.test\r\n# BEGIN Workbench\r\n127.0.0.1 b.test c.test\r\n::1 d.test\r\n10.0.0.1 far.test\r\n# END Workbench\r\n";
    let (names, block) = hosts_names(t);
    assert_eq!(names, ["localhost", "a.test", "b.test", "c.test", "d.test"]);
    assert!(block);
    assert!(!hosts_names("127.0.0.1 a.test\n").1);
}
