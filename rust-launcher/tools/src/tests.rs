//! Guard the Android-visible contract of the independent Rust build.
use super::*;

const MANIFEST: &str = include_str!("../../AndroidManifest.xml");
const ACCESSIBILITY: &str = include_str!("../../res/xml/accessibility_service_config.xml");

#[test]
fn isolated_has_one_activity_and_no_permissions_or_background_components() {
    let isolated = isolated_manifest(MANIFEST).unwrap();
    assert!(isolated.contains("com.parem.launcher.MainActivity"));
    assert!(isolated.contains(r#"android:allowBackup="false""#));
    assert!(isolated.contains("android.intent.category.LAUNCHER"));
    for token in [
        "category.HOME",
        "category.DEFAULT",
        "<uses-permission",
        "<service",
        "<receiver",
        "<provider",
        "FakeHomeActivity",
    ] {
        assert!(!isolated.contains(token), "unexpected {token}");
    }
    for leak in [
        "<uses-permission",
        "<uses-permission-sdk-23",
        "<service",
        "<provider",
        "<activity-alias",
        "<intent-filter",
        "<!-- home-only -->",
    ] {
        assert!(isolated_manifest(&format!("{MANIFEST}\n{leak}")).is_err());
    }
}

fn android_dump(
    part: &str,
    isolated: bool,
    release: bool,
    dump: impl FnOnce(&Build, &Path) -> Result<process::Output>,
) -> Result<String> {
    let sdk = env::var_os("ANDROID_HOME")
        .or_else(|| env::var_os("ANDROID_SDK_ROOT"))
        .ok_or("set ANDROID_HOME to run the Android SDK tests")?;
    let build = Build {
        root: Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_owned(),
        sdk: sdk.into(),
        abis: vec![],
        isolated,
        release,
    };
    let stage = build.root.join(format!(
        "tools/target/{part}-test-{}-{isolated}",
        process::id()
    ));
    fs::create_dir_all(&stage)?;
    let result = dump(&build, &stage);
    fs::remove_dir_all(&stage)?;
    let output = result?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?)
}

#[test]
fn linked_manifests_use_the_test_id_and_only_home_has_wallpaper_permissions() -> Result {
    for (isolated, release) in [(false, false), (true, false), (false, true), (true, true)] {
        let xml = android_dump("manifest", isolated, release, |build, stage| {
            build.resources(stage)?;
            Ok(build
                .tool("aapt2")
                .args(["dump", "xmltree"])
                .arg(stage.join("unsigned.apk"))
                .args(["--file", "AndroidManifest.xml"])
                .output()?)
        })?;
        let package = if isolated {
            "com.parem.launcher.rust.isolated"
        } else {
            "com.parem.launcher.rust"
        };
        assert!(xml.contains(&format!(r#"package="{package}""#)));
        assert_eq!(xml.contains("android:debuggable("), !release);
        assert!(xml.contains("com.parem.launcher.MainActivity"));
        assert!(xml.contains("android.intent.category.LAUNCHER"));
        assert_eq!(xml.contains("android.intent.category.HOME"), !isolated);
        assert_eq!(xml.contains("E: uses-permission"), !isolated);
        // Network-constrained JobScheduler requests require network state
        // access for apps targeting Android 14 or newer.
        for permission in ["INTERNET", "ACCESS_NETWORK_STATE", "SET_WALLPAPER"] {
            let name = format!("android.permission.{permission}");
            assert_eq!(xml.contains(&name), !isolated, "{permission}");
        }
    }
    Ok(())
}

#[test]
fn launcher_window_keeps_cutouts_clear_and_uses_the_original_fade() {
    assert!(MANIFEST.contains(r#"android:theme="@style/LauncherTheme""#));
    let styles = include_str!("../../res/values/styles.xml");
    let (theme, animation) = styles
        .split_once(r#"<style name="WindowAnimationTransition">"#)
        .unwrap();
    for (attr, value) in [
        ("windowLayoutInDisplayCutoutMode", "shortEdges"),
        ("enforceNavigationBarContrast", "false"),
        ("colorEdgeEffect", "@android:color/transparent"),
        ("windowAnimationStyle", "@style/WindowAnimationTransition"),
    ] {
        assert!(
            theme.contains(&format!(r#"name="android:{attr}">{value}</item>"#)),
            "{attr}"
        );
    }
    assert!(
        animation.contains(r#"name="android:windowEnterAnimation">@android:anim/fade_in</item>"#)
    );
    assert!(
        animation.contains(r#"name="android:windowExitAnimation">@android:anim/fade_out</item>"#)
    );
}

#[test]
fn system_component_names_and_accessibility_scope_match_the_launcher() {
    for class in [
        adapters::APP,
        adapters::BACKUP,
        adapters::ACTIVITY,
        adapters::FAKE_HOME,
        adapters::ADMIN,
        adapters::LOCK,
        adapters::QUIET,
        adapters::JOBS,
    ] {
        assert!(MANIFEST.contains(&class.replace('/', ".")), "{class}");
    }
    let (_, quiet) = MANIFEST
        .split_once("com.parem.launcher.helper.notifications.QuietNotificationListener")
        .unwrap();
    let (quiet, _) = quiet.split_once('>').unwrap();
    assert!(quiet.contains(r#"android:enabled="false""#));
    assert!(quiet.contains("android.permission.BIND_NOTIFICATION_LISTENER_SERVICE"));
    assert!(ACCESSIBILITY.contains(r#"android:packageNames="com.parem.launcher.rust""#));
    assert!(ACCESSIBILITY.contains(r#"android:accessibilityEventTypes="typeViewClicked""#));
    assert!(!ACCESSIBILITY.contains("canRetrieveWindowContent"));
}

// D8 checks the hand-emitted class files while lowering them to DEX. Check
// the actual result, including the mutable fields used by the Rust side.
#[test]
fn android_accepts_both_callback_sets() -> Result {
    for isolated in [false, true] {
        let dump = android_dump("dex", isolated, false, |build, stage| {
            build.dex(stage)?;
            Ok(build
                .tool("dexdump")
                .arg(stage.join("classes.dex"))
                .output()?)
        })?;
        let required = exports::declarations(&dump)?;
        assert_eq!(required.len(), dump.matches("NATIVE)").count());
        assert!(required.contains("Java_com_parem_launcher_MainActivity_create"));
        assert!(required.contains("Java_com_parem_launcher_rust_LockTarget_initInfo"));
        assert_eq!(
            required.contains("Java_com_parem_launcher_rust_Jobs_onStartJob"),
            !isolated
        );
        for name in [
            adapters::APP,
            adapters::ACTIVITY,
            adapters::BACKUP,
            adapters::CHANGES,
            adapters::LISTENER,
            adapters::ADAPTER,
            adapters::TORCH,
            adapters::HOME_ACTIONS,
            adapters::LOCK_TARGET,
        ] {
            assert!(dump.contains(&format!("'L{name};'")), "{name}");
        }
        for name in [
            adapters::LOCK,
            adapters::ADMIN,
            adapters::QUIET,
            adapters::JOBS,
            adapters::FAKE_HOME,
        ] {
            assert_eq!(dump.contains(&format!("'L{name};'")), !isolated, "{name}");
        }
        for field in ["nativeHandle", "count"] {
            let (_, rest) = dump.split_once(&format!("'{field}'")).unwrap();
            let mut lines = rest.lines().skip(1);
            assert!(lines.next().unwrap().ends_with("'I'"));
            assert!(lines.next().unwrap().ends_with("(PUBLIC)"));
        }
        assert_eq!(dump.matches("'onClick'").count(), 1);
        assert!(dump.contains("'(Landroid/app/Activity;II)V'"));
        assert!(
            dump.contains("'(ILandroid/view/View;Landroid/view/ViewGroup;)Landroid/view/View;'")
        );
        assert!(dump.contains(
            "'(Landroid/view/View;Landroid/view/WindowInsets;)Landroid/view/WindowInsets;'"
        ));
    }
    Ok(())
}
