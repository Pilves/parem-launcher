//! JNI resolves each generated native callback by name at first use. Check
//! the actual D8 output against every packaged library before signing.
use super::{Build, Command, Edition, Path, Result};
use std::collections::BTreeSet;

pub(super) const PAIRING: &str =
    "Java_com_parem_launcher_helper_GrayscalePairing_00024Receiver_onReceive";

fn output(command: &mut Command) -> Result<String> {
    let result = command.output()?;
    if !result.status.success() {
        return Err(format!(
            "{} failed: {}",
            command.get_program().to_string_lossy(),
            String::from_utf8_lossy(&result.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(result.stdout)?)
}

/// These adapters only need JNI's short name, with slashes converted to
/// underscores and the nested receiver's dollar sign escaped as U+0024.
pub(super) fn declarations(dump: &str) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    let mut owner = "";
    let mut method = "";
    for line in dump.lines() {
        let Some((kind, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim().trim_matches('\'');
        match kind.trim() {
            "Class descriptor" => {
                owner = value
                    .strip_prefix('L')
                    .and_then(|v| v.strip_suffix(';'))
                    .ok_or("invalid DEX class name")?;
                method = "";
            }
            "name" => method = value,
            "access" if value.contains("NATIVE") => {
                if owner.is_empty()
                    || method.is_empty()
                    || !owner
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'/' | b'$'))
                    || !method.bytes().all(|c| c.is_ascii_alphanumeric())
                {
                    return Err(format!("invalid JNI name {owner}.{method}").into());
                }
                let class = owner.replace('/', "_").replace('$', "_00024");
                let symbol = format!("Java_{class}_{method}");
                if !names.insert(symbol) {
                    return Err(format!("overloaded native method {owner}.{method}").into());
                }
                method = "";
            }
            _ => {}
        }
    }
    if names.is_empty() {
        return Err("no native callbacks in DEX dump".into());
    }
    Ok(names)
}

fn missing(required: &BTreeSet<String>, symbols: &str) -> Vec<String> {
    let exports = symbols.lines().collect::<BTreeSet<_>>();
    required
        .iter()
        .filter(|s| !exports.contains(s.as_str()))
        .cloned()
        .collect()
}

impl Build {
    pub(super) fn verify_exports(&self, stage: &Path) -> Result {
        let dex = output(self.tool("dexdump").arg(stage.join("classes.dex")))?;
        let required = declarations(&dex)?;
        if required.contains(PAIRING) != (self.edition == Edition::Full) {
            return Err("DEX receiver does not match the requested edition".into());
        }
        let mut errors = Vec::new();
        for &(abi, _) in &self.abis {
            let library = stage.join("lib").join(abi).join("libparem_launcher.so");
            let symbols = output(
                Command::new(self.ndk_bin().join("llvm-nm"))
                    .args([
                        "--dynamic",
                        "--defined-only",
                        "--extern-only",
                        "--just-symbol-name",
                    ])
                    .arg(library),
            )?;
            let absent = missing(&required, &symbols);
            if !absent.is_empty() {
                errors.push(format!("{abi}: missing {}", absent.join(", ")));
            }
            if self.edition != Edition::Full && symbols.lines().any(|name| name == PAIRING) {
                errors.push(format!("{abi}: unexpected Full-only export {PAIRING}"));
            }
        }
        if !errors.is_empty() {
            return Err(format!("invalid Rust JNI exports\n{}", errors.join("\n")).into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_dynamic_symbol_names_required_and_no_native_overloads() {
        let class = "Class descriptor : 'Lcom/parem/launcher/MainActivity;'\n";
        let method =
            "name : 'create'\ntype : '(Landroid/os/Bundle;)V'\naccess : 0x0102 (PRIVATE NATIVE)\n";
        let required = declarations(&format!("{class}{method}")).unwrap();
        let symbol = "Java_com_parem_launcher_MainActivity_create";
        assert!(missing(&required, &format!("other\n{symbol}\n")).is_empty());
        assert_eq!(missing(&required, &format!("{symbol}X")), [symbol]);
        assert!(declarations(&format!("{class}{method}{method}")).is_err());
        assert!(declarations(class).is_err());
        assert!(declarations(method).is_err());
    }
}
