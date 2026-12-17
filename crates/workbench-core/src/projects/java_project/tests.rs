use std::fs;
use std::path::Path;

use super::*;
use crate::testing::TestDir;

fn write(p: &Path, text: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

#[test]
fn the_line_of_every_way_of_writing_a_version() {
    for (raw, line) in [
        ("17", Some(17)),
        ("17.0.9", Some(17)),
        ("temurin-17.0.9+9", Some(17)),
        ("17.0.9-tem", Some(17)),
        ("openjdk64-21.0.2", Some(21)),
        ("temurin@25", Some(25)),
        ("1.8", Some(8)),
        ("1.8.0_514", Some(8)),
        ("lts", None),
        ("", None),
    ] {
        assert_eq!(parse_line(raw), line, "{raw}");
    }
}

#[test]
fn each_marker_in_its_order() {
    let t = TestDir::new("java-markers");
    let p = t.path.join("app");
    let found = |p: &Path| detect(p).map(|s| (s.source, s.want.map(Want::label)));
    let want = |source, label: &str| Some((source, Some(label.to_string())));
    write(
        &p.join("package.json"),
        r#"{"dependencies":{"react-native":"0.88.1"}}"#,
    );
    assert_eq!(found(&p), want(Source::ReactNative, "17+"));
    // A compatibility older than what react-native needs does not lower it.
    write(
        &p.join(r"android\app\build.gradle"),
        "android { compileOptions { sourceCompatibility JavaVersion.VERSION_1_8 } }",
    );
    assert_eq!(found(&p), want(Source::ReactNative, "17+"));
    write(
        &p.join(r"android\app\build.gradle"),
        "android { compileOptions { sourceCompatibility = JavaVersion.VERSION_21 } }",
    );
    assert_eq!(found(&p), want(Source::SourceCompatibility, "21+"));
    // A comment is not read.
    write(
        &p.join(r"android\build.gradle"),
        "// jvmToolchain(11)\n/* JavaLanguageVersion.of(8) */\n",
    );
    assert_eq!(found(&p), want(Source::SourceCompatibility, "21+"));
    write(
        &p.join(r"android\build.gradle"),
        "java { toolchain { languageVersion = JavaLanguageVersion.of(17) } }",
    );
    assert_eq!(found(&p), want(Source::Toolchain, "17"));
    write(
        &p.join(".tool-versions"),
        "nodejs 24\njava temurin-21.0.1+12\n",
    );
    assert_eq!(found(&p), want(Source::ToolVersions, "21"));
    write(&p.join(".sdkmanrc"), "# x\njava=11.0.2-tem\n");
    assert_eq!(found(&p), want(Source::Sdkmanrc, "11"));
    write(&p.join(".java-version"), "25\n");
    assert_eq!(found(&p), want(Source::JavaVersion, "25"));
    // Not a version: said, not skipped.
    write(&p.join(".java-version"), "lts\n");
    assert_eq!(found(&p), Some((Source::JavaVersion, None)));
}

#[test]
fn the_android_plugin_and_the_order_of_the_folders() {
    let t = TestDir::new("java-agp");
    let p = t.path.join("app");
    let found = |p: &Path| detect(p).map(|s| (s.source, s.want.map(Want::label), s.raw));
    let want = |source, label: &str, raw: &str| Some((source, Some(label.to_string()), raw.into()));
    write(
        &p.join(r"android\build.gradle"),
        "buildscript { dependencies { classpath('com.android.tools.build:gradle:7.4.2') } }",
    );
    assert_eq!(found(&p), want(Source::Agp, "11+", "7.4.2"));
    write(
        &p.join(r"android\settings.gradle"),
        "plugins { id(\"com.android.application\") version \"8.9.1\" apply false }",
    );
    assert_eq!(found(&p), want(Source::Agp, "17+", "8.9.1"));
    // Without a version, nothing is guessed.
    let q = t.path.join("plain");
    write(
        &q.join("build.gradle"),
        "classpath('com.android.tools.build:gradle')
id 'com.android.library'
",
    );
    assert!(detect(&q).is_none());
    // A version file of a parent loses to the Gradle files of the folder,
    // and wins over what is only inferred.
    write(
        &t.path.join(".java-version"),
        "21
",
    );
    assert_eq!(found(&p), want(Source::JavaVersion, "21", "21"));
    write(
        &p.join(r"android\app\build.gradle"),
        "kotlin { jvmToolchain(17) }",
    );
    assert_eq!(found(&p), want(Source::Toolchain, "17", "17"));
}

#[test]
fn an_old_react_native_asks_nothing() {
    let t = TestDir::new("java-old-rn");
    write(
        &t.path.join("package.json"),
        r#"{"dependencies":{"react-native":"^0.72.4"}}"#,
    );
    assert!(detect(&t.path).is_none());
    assert!(is_android(&t.path));
    assert!(!is_java_project(&t.path));
}

#[test]
fn the_wrapper_and_the_gradle_that_a_jdk_can_run() {
    let t = TestDir::new("java-gradle");
    write(
        &t.path
            .join(r"android\gradle\wrapper\gradle-wrapper.properties"),
        "distributionBase=GRADLE_USER_HOME\n\
         distributionUrl=https\\://services.gradle.org/distributions/gradle-9.4.1-bin.zip\n",
    );
    assert_eq!(gradle_version(&t.path).as_deref(), Some("9.4.1"));
    for (gradle, java, cannot) in [
        ("9.4.1", 11, true),
        ("9.4.1", 17, false),
        ("9.4.1", 25, false),
        ("9.0", 25, true),
        ("8.4", 21, true),
        ("8.5", 21, false),
        ("7.2", 17, true),
        ("7.2", 8, false),
        ("8.0", 99, false),
    ] {
        assert_eq!(
            gradle_cannot_run_on(gradle, java),
            cannot,
            "{gradle} {java}"
        );
    }
}

#[test]
fn local_properties_gives_the_sdk_folder() {
    let t = TestDir::new("java-local");
    assert!(local_sdk_dir(&t.path).is_none());
    write(
        &t.path.join(r"android\local.properties"),
        "# written by Android Studio\nsdk.dir=C\\:\\\\Android\\\\Sdk\n",
    );
    assert_eq!(
        local_sdk_dir(&t.path).unwrap(),
        Path::new(r"C:\Android\Sdk")
    );
}

mod pc {
    use super::write;
    use crate::doctor::{Check, DoctorEnv, run};
    use crate::integration::java_env;
    use crate::platform::env::ValueKind;
    use crate::testing::{TestDir, TestKey, fake_java_install};
    use crate::tools::{Tool, use_version};

    struct NoProbe;
    impl crate::php::profile::ModuleProbe for NoProbe {
        fn builtins(&self, _: &crate::php::discovery::PhpInstall) -> crate::Result<Vec<String>> {
            Ok(vec![])
        }
    }

    const WRAPPER: &str =
        "distributionUrl=https\\://services.gradle.org/distributions/gradle-9.4.1-bin.zip\n";

    #[test]
    fn projects_say_their_jdk_and_what_is_wrong_with_it() {
        let t = TestDir::new("java-projects");
        let l = t.layout();
        let apps = l.apps_dir();
        let expo = apps.join("expo");
        write(
            &expo.join("package.json"),
            r#"{"dependencies":{"expo":"58","react-native":"0.88.1"}}"#,
        );
        write(
            &expo.join(r"android\gradle\wrapper\gradle-wrapper.properties"),
            WRAPPER,
        );
        let api = apps.join("api");
        write(
            &api.join("build.gradle"),
            "java { toolchain { languageVersion = JavaLanguageVersion.of(21) } }",
        );
        write(&apps.join(r"odd\.java-version"), "lts\n");
        write(&apps.join(r"odd\pom.xml"), "<project/>");

        let list = || crate::projects::list(&l).unwrap();
        let get = |name: &str| list().into_iter().find(|p| p.name == name).unwrap();
        let codes =
            |name: &str| -> Vec<String> { get(name).issues.into_iter().map(|i| i.code).collect() };
        let e = get("expo");
        assert_eq!(e.kind, "expo");
        let j = e.java.unwrap();
        assert_eq!(j.wants.as_deref(), Some("17+"));
        assert_eq!(j.gradle.as_deref(), Some("9.4.1"));
        assert_eq!(get("api").kind, "java");
        // No JDK of Workbench: nothing to complain about.
        assert!(codes("expo").is_empty() && codes("api").is_empty() && codes("odd").is_empty());

        fake_java_install(&l, "11.0.33.1");
        use_version(&l, Tool::Java, "11").unwrap();
        assert_eq!(codes("expo"), ["java-missing", "java-gradle-incompatible"]);
        assert_eq!(codes("api"), ["java-missing"]);
        assert_eq!(codes("odd"), ["java-not-understood"]);

        fake_java_install(&l, "25.0.5.1");
        assert_eq!(
            codes("expo"),
            ["java-not-active", "java-gradle-incompatible"]
        );
        assert_eq!(
            get("expo").java.unwrap().installed.as_deref(),
            Some("25.0.5.1")
        );
        use_version(&l, Tool::Java, "25").unwrap();
        assert!(codes("expo").is_empty(), "{:?}", codes("expo"));
        // The toolchain asks 21 exactly.
        assert_eq!(codes("api"), ["java-missing"]);
        fake_java_install(&l, "21.0.13.1");
        assert_eq!(codes("api"), ["java-not-active"]);
    }

    #[test]
    fn the_environment_and_the_android_checks() {
        let t = TestDir::new("java-env");
        let l = t.layout();
        let k = TestKey::new("java-env");
        let home = t.path.join("home");
        let sdk = t.path.join("Sdk");
        k.set_user_path(r"C:\Users\x\bin", ValueKind::Sz);
        k.set_system_path(r"C:\Windows", ValueKind::Sz);
        let doctor = || -> Vec<&'static str> {
            run(&DoctorEnv {
                layout: &l,
                user: k.user(),
                system: k.system(),
                vc: None,
                probe: &NoProbe,
                git_global: None,
            })
            .into_iter()
            .filter(|f| f.check == Check::Java)
            .map(|f| f.code)
            .collect()
        };
        assert!(
            doctor().is_empty(),
            "no Android app, no SDK: nothing to say"
        );
        let app = l.apps_dir().join("expo");
        write(
            &app.join("package.json"),
            r#"{"dependencies":{"react-native":"0.88.1"}}"#,
        );
        assert_eq!(doctor(), ["android-home-missing"]);

        k.set_user_value("ANDROID_HOME", &sdk.display().to_string(), ValueKind::Sz);
        assert_eq!(doctor(), ["android-home-invalid"]);
        write(&sdk.join(r"platform-tools\adb.exe"), "");
        std::fs::create_dir_all(sdk.join(r"platforms\android-36")).unwrap();
        k.set_user_value("ANDROID_SDK_ROOT", r"C:\other", ValueKind::Sz);
        let mut found = doctor();
        found.sort_unstable();
        assert_eq!(
            found,
            [
                "android-cmdline-tools-missing",
                "android-platform-tools-path",
                "android-sdk-root-differs"
            ]
        );

        // The values of the profile are shown as %USERPROFILE%.
        let jdk = fake_java_install(&l, "17.0.21.1");
        k.set_user_value("JAVA_HOME", &jdk.display().to_string(), ValueKind::Sz);
        k.set_user_value(
            "GRADLE_USER_HOME",
            &home.join(".gradle").display().to_string(),
            ValueKind::Sz,
        );
        std::fs::create_dir_all(home.join(r".gradle\wrapper\dists\gradle-9.4.1-bin")).unwrap();
        let env = java_env::read(&l, &k.user(), &k.system(), &home);
        let used = env.effective.as_ref().unwrap();
        assert!(used.ours && used.exists);
        assert_eq!(used.version.as_deref(), Some("17.0.21.1"));
        assert_eq!(env.gradle.user_home, r"%USERPROFILE%\.gradle");
        assert_eq!(env.gradle.dists, ["gradle-9.4.1-bin"]);
        assert_eq!(env.android.platforms, ["android-36"]);

        write(
            &app.join(r"android\local.properties"),
            "sdk.dir=C\\:\\\\elsewhere\n",
        );
        let w = java_env::which(&l, &app, &env);
        assert_eq!(w.wants.as_deref(), Some("17+"));
        assert_eq!(w.installed.as_deref(), Some("17.0.21.1"));
        assert_eq!(w.fits, Some(true));
        assert!(w.other_sdk);
    }
}
