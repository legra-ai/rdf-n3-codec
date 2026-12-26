//! What the writer refuses.

mod support;

use std::num::NonZeroUsize;

use iri_namespace::PrefixLabel;
use rdf_n3_codec::{
    BlankNodeView, DatatypeOrigin, FormulaId, Item, LiteralView, N3Reader, N3Writer, Quantifier,
    Statement, Term, VariableKind, VariableView, WriteError, WriteLimits,
};
use support::{
    LIMITS, WRITE_LIMITS, copy, iri,
    make::{Make, ONE},
};

/// The error of the last of `items`.
async fn refused(items: &[Item<'_>]) -> WriteError {
    let mut writer = N3Writer::new(Vec::new(), WRITE_LIMITS);
    let (last, before) = items.split_last().unwrap();
    for item in before {
        writer.write_item(item).await.unwrap();
    }
    let error = writer.write_item(last).await.unwrap_err();
    let stopped = writer.write_item(last).await.unwrap_err();
    assert!(matches!(stopped, WriteError::Stopped), "{stopped:?}");
    assert!(matches!(writer.finish().await, Err(WriteError::Stopped)));
    error
}

#[tokio::test]
async fn what_n3_cannot_say_is_refused() {
    let make = Make::new();
    let start = |formula| Item::FormulaStart {
        formula,
        parent: FormulaId::DOCUMENT,
    };
    let end = Item::FormulaEnd { formula: ONE };
    let blank = |formula, label| Term::BlankNode(BlankNodeView::new(formula, label));
    let variable = |kind, name| VariableView::new(kind, name, FormulaId::DOCUMENT);
    let formula = make.about(Term::Formula(ONE));
    let other = Item::Statement(Statement::new(make.a(), make.a(), Term::Formula(ONE)));

    let error = refused(&[start(ONE), end, formula, make.about(make.a()), formula]).await;
    assert!(
        matches!(error, WriteError::UnavailableFormula(ONE)),
        "{error}"
    );
    let error = refused(&[start(ONE), end, other, other]).await;
    assert!(
        matches!(error, WriteError::UnavailableFormula(ONE)),
        "{error}"
    );
    assert!(matches!(
        refused(&[formula]).await,
        WriteError::UnavailableFormula(_)
    ));
    assert!(matches!(
        refused(&[start(ONE), make.about(make.a())]).await,
        WriteError::OtherFormula(_)
    ));
    assert!(matches!(refused(&[end]).await, WriteError::OtherFormula(_)));
    let document = Item::FormulaEnd {
        formula: FormulaId::DOCUMENT,
    };
    assert!(matches!(
        refused(&[document]).await,
        WriteError::OtherFormula(_)
    ));
    assert!(matches!(
        refused(&[start(ONE), end, start(ONE)]).await,
        WriteError::FormulaOrder(_)
    ));

    assert!(matches!(
        refused(&[make.about(blank(ONE, "x"))]).await,
        WriteError::OtherBlankNode { .. }
    ));
    for label in ["", "a b", "x.", "[]", "[]x", "-x"] {
        let error = refused(&[make.about(blank(FormulaId::DOCUMENT, label))]).await;
        assert!(
            matches!(error, WriteError::BlankNodeLabel(_)),
            "{label}: {error}"
        );
    }

    let quick = |name| make.about(Term::Variable(variable(VariableKind::Quick, name)));
    for name in ["", "a b"] {
        assert!(
            matches!(refused(&[quick(name)]).await, WriteError::VariableName(_)),
            "{name}"
        );
    }
    let universal = variable(VariableKind::Universal, "urn:a");
    let declared = Item::Quantifier(Quantifier {
        variable: universal,
    });
    let error = refused(&[make.about(Term::Variable(universal))]).await;
    assert!(
        matches!(error, WriteError::UndeclaredVariable(_)),
        "{error}"
    );
    let error = refused(&[declared, make.about(make.a())]).await;
    assert!(matches!(error, WriteError::QuantifiedIri(_)), "{error}");

    let lang_string = iri(rdf_structural_model::RDF_LANG_STRING);
    let literal = LiteralView::typed("x", (&lang_string).into(), DatatypeOrigin::Written);
    let error = refused(&[make.about(Term::Literal(literal))]).await;
    assert!(matches!(error, WriteError::MissingLanguage), "{error}");
}

#[tokio::test]
async fn broken_lists_are_refused() {
    let make = Make::new();
    let node = |label| Term::BlankNode(BlankNodeView::new(FormulaId::DOCUMENT, label));
    let (first, rest) = (
        Term::Iri((&make.first).into()),
        Term::Iri((&make.rest).into()),
    );
    let link = |s, p, o| Item::Statement(Statement::new(s, p, o).in_list());
    let start = link(node("l"), first, make.a());
    for items in [
        vec![link(node("l"), rest, node("m"))],
        vec![link(make.a(), first, make.a())],
        vec![link(node("l"), make.a(), make.a())],
        vec![start, link(node("m"), rest, node("n"))],
        vec![start, link(node("l"), rest, make.a())],
    ] {
        let error = refused(&items).await;
        assert!(matches!(error, WriteError::List(_)), "{error}");
    }
    let error = refused(&[start, make.about(make.a())]).await;
    assert!(matches!(error, WriteError::Incomplete), "{error}");
    let mut writer = N3Writer::new(Vec::new(), WRITE_LIMITS);
    writer.write_item(&start).await.unwrap();
    assert!(matches!(writer.finish().await, Err(WriteError::Incomplete)));
}

#[tokio::test]
async fn limits() {
    let limits = WriteLimits {
        held_bytes: NonZeroUsize::new(64).unwrap(),
        prefixes: 1,
    };
    let try_copy = async |body: &str| {
        let mut reader = N3Reader::new(body.as_bytes(), LIMITS);
        let writer = N3Writer::new(Vec::new(), limits)
            .with_nesting_limit(2)
            .with_quantifier_limit(2);
        copy(&mut reader, writer).await
    };
    let statement = "<urn:abc> <urn:b> 1 . ".repeat(1_000);
    assert!(
        try_copy(&statement).await.is_ok(),
        "written text is not held"
    );
    for body in [
        format!("{{ {statement} }} ."),
        format!("( {} ) .", "1 ".repeat(64)),
        format!("<urn:a> <urn:b> \"{}\" .", "x".repeat(65)),
    ] {
        let error = try_copy(&body).await.unwrap_err();
        assert!(
            matches!(error, WriteError::HeldTextLimit { limit: 64 }),
            "{error}"
        );
    }
    assert!(try_copy("{ { } . } .").await.is_ok());
    let error = try_copy("{ { { } . } . } .").await.unwrap_err();
    assert!(
        matches!(error, WriteError::NestingLimit { limit: 2 }),
        "{error}"
    );
    let error = try_copy("@forAll <urn:a>, <urn:b>, <urn:c> .")
        .await
        .unwrap_err();
    assert!(
        matches!(error, WriteError::QuantifierLimit { limit: 2 }),
        "{error}"
    );

    let mut writer = N3Writer::new(Vec::new(), limits);
    let label = |text| PrefixLabel::try_new(text).unwrap();
    writer
        .write_prefix(&label("a"), &iri("urn:a"))
        .await
        .unwrap();
    writer
        .write_prefix(&label("a"), &iri("urn:b"))
        .await
        .unwrap();
    let error = writer
        .write_prefix(&label("b"), &iri("urn:b"))
        .await
        .unwrap_err();
    assert!(
        matches!(error, WriteError::PrefixLimit { limit: 1 }),
        "{error}"
    );
}

#[tokio::test]
async fn prefixes_wait_for_no_formula() {
    let mut writer = N3Writer::new(Vec::new(), WRITE_LIMITS);
    let start = Item::FormulaStart {
        formula: ONE,
        parent: FormulaId::DOCUMENT,
    };
    writer.write_item(&start).await.unwrap();
    let label = PrefixLabel::try_new("a").unwrap();
    let error = writer
        .write_prefix(&label, &iri("urn:a"))
        .await
        .unwrap_err();
    assert!(matches!(error, WriteError::Incomplete), "{error}");
}
