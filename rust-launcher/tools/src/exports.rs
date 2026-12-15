//! JNI resolves each generated native callback by name at first use. Check
//! the actual D8 output against every packaged library before signing.
use super::{Build, Command, Path, Result};
use std::collections::BTreeSet;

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

/// Our generated names are plain ASCII and native methods are never
/// overloaded. Reject a future stub needing JNI's long name or escapes.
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
                        .all(|c| c.is_ascii_alphanumeric() || c == b'/')
                    || !method.bytes().all(|c| c.is_ascii_alphanumeric())
                {
                    return Err(format!("invalid JNI name {owner}.{method}").into());
                }
                let symbol = format!("Java_{}_{method}", owner.replace('/', "_"));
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
                errors.push(format!("{abi}: {}", absent.join(", ")));
            }
        }
        if !errors.is_empty() {
            return Err(format!("missing Rust JNI exports\n{}", errors.join("\n")).into());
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
