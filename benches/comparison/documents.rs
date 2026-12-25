//! What is read.

use std::fmt::Write as _;

pub struct Document {
    pub name: &'static str,
    pub text: String,
}

impl Document {
    const BLOCKS: usize = 20_000;
    /// The size of a smoke test, without `--bench`.
    const SMOKE_BLOCKS: usize = 8;
    const PREFIXES: &str = "@prefix ex: <http://example.org/vocab#> .\n\
         @prefix res: <http://example.org/resource/> .\n\
         @prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n";

    /// Generated data and rules, and the file that `BENCH_FILE` names.
    pub fn all() -> Vec<Self> {
        let blocks = std::env::var("BENCH_BLOCKS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(if std::env::args().any(|arg| arg == "--bench") {
                Self::BLOCKS
            } else {
                Self::SMOKE_BLOCKS
            });
        let mut all = vec![
            Self::generate("data", blocks, Self::data),
            Self::generate("rules", blocks, Self::rule),
        ];
        if let Some(path) = std::env::var_os("BENCH_FILE") {
            all.push(Self {
                name: "file",
                text: std::fs::read_to_string(path).expect("BENCH_FILE is readable"),
            });
        }
        all
    }

    fn generate(name: &'static str, blocks: usize, block: fn(&mut String, usize)) -> Self {
        let mut text = Self::PREFIXES.to_owned();
        for index in 0..blocks {
            block(&mut text, index);
        }
        Self { name, text }
    }

    /// The syntax that N3 shares with Turtle; the same block as in the
    /// benchmark of rdf-turtle-codec.
    fn data(text: &mut String, index: usize) {
        writeln!(
            text,
            "res:s{index} a ex:Class{class} ;\n    \
             ex:label \"Resource {index} with \\\"quotes\\\"\\n\"@en , \"Ressource {index}\"@fr ;\n    \
             ex:count {index} ;\n    ex:ratio {index}.5 ;\n    ex:flag true ;\n    \
             ex:typed \"{index}\"^^xsd:long ;\n    \
             ex:link res:s{link} , <http://example.org/other/{index}> ;\n    \
             ex:node [ ex:p{property} \"nested {index}\" ; ex:q _:b{blank} ] ;\n    \
             ex:list ( res:a{member} \"x\" {index} ) .",
            class = index % 7,
            link = index * 7,
            property = index % 5,
            blank = index % 100,
            member = index % 3,
        )
        .expect("a string takes all text");
    }

    /// Formulas, variables, implications and paths.
    fn rule(text: &mut String, index: usize) {
        writeln!(
            text,
            "{{ ?x ex:parent ?y . ?y ex:sister ?z ; ex:age {index} . ?z!ex:name ex:is \"n{index}\" }}\n\
             => {{ ?x ex:aunt ?z . {{ ?x ex:knows res:r{index} }} ex:saidBy ( ?y ?z ) }} .\n\
             res:a{index} = res:b{index} ."
        )
        .expect("a string takes all text");
    }
}
