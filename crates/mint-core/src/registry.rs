//! Side-specific class registries. Class modules never depend on a registry.
use crate::config::Registry;

pub struct Entry {
    pub name: String,
    pub require: String,
}
pub fn emit(mode: Registry, entries: &[Entry]) -> String {
    let mut out = "--!strict\n-- [mint] generated class registry\n".to_owned();
    match mode {
        Registry::Eager => {
            out.push_str("return {\n");
            for entry in entries {
                out.push_str(&format!("    {} = {},\n", entry.name, entry.require));
            }
            out.push_str("}\n");
        }
        Registry::Lazy => {
            out.push_str("local loaders: { [string]: () -> any } = {\n");
            for entry in entries {
                out.push_str(&format!(
                    "    {} = function() return {} end,\n",
                    entry.name, entry.require
                ));
            }
            out.push_str("}\nlocal registry: { [string]: any } = {}\nreturn setmetatable(registry, {\n    __index = function(t: { [string]: any }, key: string): any\n        local load = loaders[key]\n        if load then\n            local value = load()\n            rawset(t, key, value)\n            return value\n        end\n        return nil\n    end,\n})\n");
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registry_shapes_parse_and_contain_only_entries() {
        let entries = [Entry {
            name: "Hero".into(),
            require: "require('./Hero')".into(),
        }];
        for mode in [Registry::Eager, Registry::Lazy] {
            let output = emit(mode, &entries);
            assert!(output.contains("Hero = "));
            assert!(full_moon::parse(&output).is_ok());
        }
    }
}
