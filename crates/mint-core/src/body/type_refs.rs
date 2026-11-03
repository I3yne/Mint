//! Collect type-name references without mistaking table keys or type binders
//! for imports. The index resolves these names against project classes.
use full_moon::{
    ast::{
        self,
        luau::{GenericDeclaration, GenericParameterInfo, TypeInfo},
    },
    node::Node,
    tokenizer::TokenReference,
    visitors::Visitor,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeReference {
    pub name: String,
    pub offset: usize,
    pub module_qualified: bool,
}
#[derive(Default)]
struct Collector {
    blocks: Vec<(usize, usize)>,
    bindings: Vec<(String, usize, usize)>,
    references: Vec<TypeReference>,
}
fn range(node: &impl Node) -> (usize, usize) {
    node.range()
        .map(|(start, end)| (start.bytes(), end.bytes()))
        .unwrap_or((0, usize::MAX))
}
impl Collector {
    fn reference(&mut self, token: &TokenReference, module_qualified: bool) {
        self.references.push(TypeReference {
            name: token.token().to_string(),
            offset: token.token().start_position().bytes(),
            module_qualified,
        });
    }
    fn generics(&mut self, declaration: Option<&GenericDeclaration>, start: usize, end: usize) {
        if let Some(declaration) = declaration {
            for generic in declaration.generics().iter() {
                let token = match generic.parameter() {
                    GenericParameterInfo::Name(token)
                    | GenericParameterInfo::Variadic { name: token, .. } => token,
                    _ => continue,
                };
                self.bindings.push((token.token().to_string(), start, end));
            }
        }
    }
}
impl Visitor for Collector {
    fn visit_block(&mut self, block: &ast::Block) {
        self.blocks.push(range(block));
    }
    fn visit_block_end(&mut self, _: &ast::Block) {
        self.blocks.pop();
    }
    fn visit_type_declaration(&mut self, declaration: &ast::luau::TypeDeclaration) {
        let (scope_start, scope_end) = self.blocks.last().copied().unwrap_or((0, usize::MAX));
        self.bindings.push((
            declaration.type_name().token().to_string(),
            scope_start,
            scope_end,
        ));
        let (start, end) = range(declaration);
        self.generics(declaration.generics(), start, end);
    }
    fn visit_function_body(&mut self, body: &ast::FunctionBody) {
        let (start, end) = range(body);
        self.generics(body.generics(), start, end);
    }
    fn visit_type_info(&mut self, info: &TypeInfo) {
        match info {
            TypeInfo::Basic(token) | TypeInfo::Generic { base: token, .. } => {
                self.reference(token, false)
            }
            TypeInfo::Module { module: token, .. } => self.reference(token, true),
            TypeInfo::Callback { generics, .. } => {
                let (start, end) = range(info);
                self.generics(generics.as_ref(), start, end);
            }
            _ => {}
        }
    }
}
/// Parse a valid Luau chunk and return unbound type-name references with byte
/// offsets into the chunk. File-level aliases in other chunks must be filtered
/// by the caller.
pub fn type_references(source: &str) -> Option<Vec<TypeReference>> {
    let ast = full_moon::parse(source).ok()?;
    let mut visitor = Collector::default();
    visitor.visit_ast(&ast);
    visitor.references.retain(|r| {
        !visitor
            .bindings
            .iter()
            .any(|(name, start, end)| name == &r.name && *start <= r.offset && r.offset <= *end)
    });
    visitor.references.sort_by_key(|r| r.offset);
    visitor.references.dedup_by(|a, b| a.offset == b.offset);
    Some(visitor.references)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identifies_types_but_not_keys_aliases_or_generics() {
        let input = "type Local = number\nlocal function f<Generic>(x: { key: Project?, v: Local }, y: Generic): Other.Type\n local v: Foo<Generic> = nil :: any\n return v\nend\n";
        let refs = type_references(input).unwrap();
        let names: Vec<_> = refs.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"Project") && names.contains(&"Other") && names.contains(&"Foo"));
        assert!(
            !names.contains(&"key") && !names.contains(&"Local") && !names.contains(&"Generic")
        );
        for reference in refs {
            assert!(input[reference.offset..].starts_with(&reference.name));
        }
    }
}
