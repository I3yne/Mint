//! Side-aware project index and explicit import-graph cycle validation.
//!
//! The parser/build pipeline supplies edges; this module does not guess imports
//! by searching source text and does not itself read or write project files.
use crate::invariant::Invariant;
use crate::{
    config::Side,
    diagnostics::{Diagnostic, Diagnostics, Span},
    schema::ClassSchema,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct ProjectClass {
    pub schema: ClassSchema,
    pub source: String,
    pub declaration: Span,
}
#[derive(Default, Debug)]
pub struct ProjectIndex {
    classes: Vec<ProjectClass>,
    named: BTreeMap<String, Vec<usize>>,
    imports: BTreeMap<usize, BTreeSet<usize>>,
    value_imports: BTreeMap<usize, BTreeSet<usize>>,
    component_uses: BTreeMap<usize, Vec<usize>>,
    services: BTreeMap<usize, BTreeSet<String>>,
    /// Classes with at least one `@remote` member, by index. Their facade is the
    /// only thing the opposite side may see.
    remotes: BTreeSet<usize>,
    replicas: BTreeSet<usize>,
}
impl ProjectIndex {
    pub fn insert(&mut self, class: ProjectClass) -> std::result::Result<usize, Diagnostics> {
        if let Some(name) = class.schema.class_name.as_ref() {
            if name == "System" {
                return Err(Diagnostic::error(
                    "MINT1406",
                    &class.schema.file,
                    &class.source,
                    class.declaration.clone(),
                    "'System' is reserved as the singleton base class",
                    "choose a different className",
                )
                .into());
            }
            if name == "Component" {
                return Err(Diagnostic::error(
                    "MINT1301",
                    &class.schema.file,
                    &class.source,
                    class.declaration.clone(),
                    "'Component' is reserved as the composition base class",
                    "rename this class; tagged instance binding still uses @component and ComponentService",
                )
                .into());
            }
            if reserved_globals().contains(name.as_str()) {
                return Err(Diagnostic::error(
                    "MINT0111",
                    &class.schema.file,
                    &class.source,
                    class.declaration.clone(),
                    format!("class name '{name}' collides with a Luau or Roblox global"),
                    "choose a different className",
                )
                .into());
            }
            if let Some(existing) = self.named.get(name) {
                for i in existing {
                    let other = &self.classes[*i];
                    if sides_overlap(&class.schema.side, &other.schema.side) {
                        let mut error = Diagnostic::error(
                            "MINT0110",
                            &class.schema.file,
                            &class.source,
                            class.declaration.clone(),
                            format!("duplicate className '{name}' on overlapping sides"),
                            "rename one class or use distinct client and server sides",
                        );
                        error
                            .related
                            .push(format!("{}:{}", other.schema.file, other.declaration.line));
                        return Err(error.into());
                    }
                }
            }
        }
        let id = self.classes.len();
        if let Some(name) = &class.schema.class_name {
            self.named.entry(name.clone()).or_default().push(id);
        }
        self.classes.push(class);
        Ok(id)
    }
    pub fn classes_mut(&mut self) -> &mut [ProjectClass] {
        &mut self.classes
    }
    pub fn classes(&self) -> &[ProjectClass] {
        &self.classes
    }
    pub fn resolve(&self, name: &str, from: &Side) -> Option<usize> {
        self.named.get(name)?.iter().copied().find(|i| {
            from.sees(&self.classes[*i].schema.side)
                    // A facade is a shared module, so a class that declares
                    // remotes resolves through it from either side and from
                    // shared code (replication §2.4). The stub itself fails
                    // loudly at runtime if it is called where it cannot work.
                    // `@replicated` produces a facade for the same reason and
                    // of the same shape: `<Class>Replica.luau`. Without it a
                    // client cannot name the class at all, so `Enemy.onEach(...)`
                    // was MINT0901 long before it could resolve (D077).
                    || self.has_facade(*i)
        })
    }

    /// Records that `index`'s class has replicated fields, and therefore gets a
    /// `<Class>Replica.luau` facade reachable from every side.
    pub fn mark_replica(&mut self, index: usize) {
        self.replicas.insert(index);
    }

    /// Whether the class at `index` has replicated fields.
    pub fn has_replicas(&self, index: usize) -> bool {
        self.replicas.contains(&index)
    }
    /// Records that `index`'s class declares at least one `@remote`.
    pub fn mark_remote(&mut self, index: usize) {
        self.remotes.insert(index);
    }
    /// Whether the class at `index` declares at least one `@remote`.
    pub fn has_remotes(&self, index: usize) -> bool {
        self.remotes.contains(&index)
    }
    /// Whether any class in the project declares a `@remote`.
    pub fn has_remotes_at_least_one(&self) -> bool {
        !self.remotes.is_empty()
    }
    /// Whether a class generates a facade module that the opposite side can
    /// require: `<Class>Remotes.luau` for `@remote`, `<Class>Replica.luau` for
    /// `@replicated`. Both are shared modules exporting a reduced surface, which
    /// is what makes a cross-side reference legal instead of an error.
    pub fn has_facade(&self, index: usize) -> bool {
        self.remotes.contains(&index) || self.replicas.contains(&index)
    }
    /// Caller supplies indices previously returned by `insert`.
    pub fn add_import(&mut self, from: usize, to: usize) -> std::result::Result<(), &'static str> {
        if from >= self.classes.len() || to >= self.classes.len() {
            return Err("unknown project class index");
        }
        let from_side = self.classes[from].schema.side;
        // A class that generates a facade is reachable from the opposite side
        // through it; every other cross-side import stays an error.
        if !from_side.sees(&self.classes[to].schema.side) && !self.has_facade(to) {
            return Err("side-incompatible import");
        }
        self.imports.entry(from).or_default().insert(to);
        Ok(())
    }
    /// Ordered composition edges also participate in build dependencies.
    pub fn add_component_use(
        &mut self,
        from: usize,
        to: usize,
    ) -> std::result::Result<(), &'static str> {
        self.add_import(from, to)?;
        self.component_uses.entry(from).or_default().push(to);
        Ok(())
    }
    pub fn components_from(&self, from: usize) -> impl Iterator<Item = usize> + '_ {
        self.component_uses
            .get(&from)
            .into_iter()
            .flatten()
            .copied()
    }
    pub fn add_value_import(
        &mut self,
        from: usize,
        to: usize,
    ) -> std::result::Result<(), &'static str> {
        self.add_import(from, to)?;
        self.value_imports.entry(from).or_default().insert(to);
        Ok(())
    }
    pub fn value_imports_from(&self, id: usize) -> impl Iterator<Item = usize> + '_ {
        self.value_imports.get(&id).into_iter().flatten().copied()
    }
    pub fn add_service(&mut self, from: usize, name: &str) {
        self.services
            .entry(from)
            .or_default()
            .insert(name.to_owned());
    }
    pub fn services_from(&self, id: usize) -> impl Iterator<Item = &str> + '_ {
        self.services
            .get(&id)
            .into_iter()
            .flatten()
            .map(String::as_str)
    }
    pub fn imports_from(&self, id: usize) -> impl Iterator<Item = usize> + '_ {
        self.imports.get(&id).into_iter().flatten().copied()
    }
    /// Return dependency-first layers for selected classes, including paths
    /// through unselected classes. Selected dependencies must finish first even
    /// when their connecting imports pass through an ordinary class.
    pub fn dependency_layers(
        &self,
        selected: &[usize],
    ) -> std::result::Result<Vec<Vec<usize>>, Diagnostics> {
        let cycles = self.check_cycles();
        if !cycles.0.is_empty() {
            return Err(cycles);
        }
        let mut remaining: BTreeSet<usize> = selected.iter().copied().collect();
        assert!(
            remaining.iter().all(|id| *id < self.classes.len()),
            "unknown project class index"
        );
        let mut layers = Vec::new();
        while !remaining.is_empty() {
            let layer: Vec<usize> = remaining
                .iter()
                .copied()
                .filter(|id| {
                    let mut visited = BTreeSet::new();
                    let mut pending: Vec<_> = self.imports_from(*id).collect();
                    while let Some(dependency) = pending.pop() {
                        if remaining.contains(&dependency) {
                            return false;
                        }
                        if visited.insert(dependency) {
                            pending.extend(self.imports_from(dependency));
                        }
                    }
                    true
                })
                .collect();
            // A cycle is checked above, so the induced graph is also acyclic.
            assert!(!layer.is_empty(), "cycle escaped project validation");
            for id in &layer {
                remaining.remove(id);
            }
            layers.push(layer);
        }
        Ok(layers)
    }
    pub fn check_cycles(&self) -> Diagnostics {
        fn visit(
            index: &ProjectIndex,
            node: usize,
            color: &mut [u8],
            stack: &mut Vec<usize>,
            errors: &mut Diagnostics,
        ) {
            color[node] = 1;
            stack.push(node);
            if let Some(edges) = index.imports.get(&node) {
                for &next in edges {
                    match color[next] {
                        0 => visit(index, next, color, stack, errors),
                        1 => {
                            let start = stack
                                .iter()
                                .position(|n| *n == next)
                                .invariant("active node is on the stack");
                            let system_cycle = stack[start..]
                                .iter()
                                .all(|id| index.classes[*id].schema.parent == "System");
                            let cycle = stack[start..]
                                .iter()
                                .chain(std::iter::once(&next))
                                .map(|id| {
                                    let schema = &index.classes[*id].schema;
                                    if system_cycle {
                                        schema.class_name.as_deref().unwrap_or(&schema.name)
                                    } else {
                                        &schema.file
                                    }
                                })
                                .collect::<Vec<_>>()
                                .join(" -> ");
                            let class = &index.classes[node];
                            errors.push(Diagnostic::error("MINT0601", &class.schema.file, &class.source,
                                class.declaration.clone(), format!("cyclic class imports: {cycle}"),
                                "split shared state into a third System or module, or communicate by signal to break the cycle"));
                        }
                        _ => {}
                    }
                }
            }
            stack.pop();
            color[node] = 2;
        }
        let mut errors = Diagnostics::default();
        let mut color = vec![0; self.classes.len()];
        for node in 0..self.classes.len() {
            if color[node] == 0 {
                visit(self, node, &mut color, &mut vec![], &mut errors);
            }
        }
        errors
    }
}
fn sides_overlap(a: &Side, b: &Side) -> bool {
    a == b || *a == Side::Shared || *b == Side::Shared
}
fn reserved_globals() -> &'static BTreeSet<String> {
    static SET: std::sync::OnceLock<BTreeSet<String>> = std::sync::OnceLock::new();
    SET.get_or_init(|| {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../../data/reserved-globals.json"))
                .invariant("generated global data must be valid JSON");
        data["names"]
            .as_array()
            .invariant("names array")
            .iter()
            .filter_map(|v| v.as_str())
            .map(str::to_owned)
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn class(name: &str, file: &str, side: Side) -> ProjectClass {
        let mut schema = ClassSchema::new(name, file, side);
        schema.class_name = Some(name.to_owned());
        ProjectClass {
            schema,
            source: format!("className {name}\n"),
            declaration: Span {
                start: 0,
                end: 9,
                line: 1,
                column: 1,
            },
        }
    }
    #[test]
    fn side_visibility_and_duplicates() {
        let mut p = ProjectIndex::default();
        let server = p.insert(class("Warrior", "s.mint", Side::Server)).unwrap();
        let client = p.insert(class("Warrior", "c.mint", Side::Client)).unwrap();
        assert_eq!(p.resolve("Warrior", &Side::Server), Some(server));
        assert_eq!(p.resolve("Warrior", &Side::Client), Some(client));
        assert_eq!(p.resolve("Warrior", &Side::Shared), None);
        assert_eq!(
            p.insert(class("Warrior", "shared.mint", Side::Shared))
                .unwrap_err()
                .0[0]
                .code,
            "MINT0110"
        );
        assert!(p.add_import(server, client).is_err());
    }
    #[test]
    fn dependency_layers_start_dependencies_first_and_parallelize_peers() {
        let mut p = ProjectIndex::default();
        let score = p
            .insert(class("Score", "score.mint", Side::Server))
            .unwrap();
        let wave = p.insert(class("Wave", "wave.mint", Side::Server)).unwrap();
        let network = p
            .insert(class("Network", "network.mint", Side::Server))
            .unwrap();
        let hud = p.insert(class("Hud", "hud.mint", Side::Server)).unwrap();
        p.add_import(wave, score).unwrap();
        p.add_import(hud, score).unwrap();
        p.add_import(hud, network).unwrap();
        assert_eq!(
            p.dependency_layers(&[hud, wave, network, score, score])
                .unwrap(),
            vec![vec![score, network], vec![wave, hud]]
        );
        // Dependencies outside this selected side's induced graph do not block.
        assert_eq!(
            p.dependency_layers(&[wave, hud]).unwrap(),
            vec![vec![wave, hud]]
        );
        // A selected dependency reachable through an ordinary class still orders
        // startup, even though the intermediate class is not itself in the layers.
        let bridge = p
            .insert(class("Bridge", "bridge.mint", Side::Server))
            .unwrap();
        p.add_import(bridge, network).unwrap();
        p.add_import(wave, bridge).unwrap();
        assert_eq!(
            p.dependency_layers(&[wave, network]).unwrap(),
            vec![vec![network], vec![wave]]
        );
        p.add_import(score, wave).unwrap();
        let errors = p.dependency_layers(&[score, wave]).unwrap_err();
        assert_eq!(errors.0[0].code, "MINT0601");
        assert!(
            errors.0[0]
                .message
                .contains("score.mint -> wave.mint -> score.mint")
        );
    }
    #[test]
    fn globals_and_cycles() {
        let mut p = ProjectIndex::default();
        assert_eq!(
            p.insert(class("Vector3", "a.mint", Side::Shared))
                .unwrap_err()
                .0[0]
                .code,
            "MINT0111"
        );
        let a = p.insert(class("Foo", "foo.mint", Side::Shared)).unwrap();
        let b = p.insert(class("Bar", "bar.mint", Side::Shared)).unwrap();
        p.add_import(a, b).unwrap();
        p.add_import(b, a).unwrap();
        let errors = p.check_cycles();
        assert_eq!(errors.0.len(), 1);
        assert_eq!(errors.0[0].code, "MINT0601");
        assert_eq!(errors.0[0].file, "bar.mint");
        assert_eq!(errors.0[0].span.line, 1);
        assert_eq!(errors.0[0].span.column, 1);
        assert!(errors.0[0].fix.contains("third System"));
        assert!(errors.0[0].fix.contains("signal"));
        assert!(
            errors.0[0]
                .message
                .contains("foo.mint -> bar.mint -> foo.mint")
        );
    }
}
