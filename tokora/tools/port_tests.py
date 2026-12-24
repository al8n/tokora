#!/usr/bin/env python3
"""Moves tests of today's parsers to `tokora::next`.

    port_tests.py <old test file> <new module file>

It rewrites what is the same everywhere: signatures over an input and a context, the drivers, and the
names that changed. What it does not know it leaves as it is, so the compiler shows it, and it prints
what it still sees of the old layer.
"""

import re
import sys

LEXER = r"(?:common::)?\w*Lexer<'inp>"
INPUT = r"&mut\s+InputRef<\s*'inp,\s*'_,\s*" + LEXER + r",\s*Ctx,?\s*>"

# What stands in place of a function whose arguments were a peeked window and an emitter.
LOOK = re.compile(
    r"mut\s+(\w+):\s*Peeked<'_,\s*'inp,\s*" + LEXER + r",\s*(U\d+)>,\s*"
    r"_?\w*:\s*EmitterView<'_,\s*'inp,\s*" + LEXER + r",\s*Ctx::Emitter>,?\s*"
)


def cx_of(text):
    """The bound for a file's lexer: `TestCx` for `TestLexer`, `PadCx` for `PadLexer`."""
    got = re.search(r"(\w*)Lexer<'inp>", text)
    return (got[1] if got else "Test") + "Cx"


def closures(text):
    """Closures that spell the input's type, or a window with an emitter."""
    fails = r"Result<(?P<out>[^{|]*?),\s*(?:\(\)|\w+|<Ctx::Emitter as Emitter<'inp,\s*" + LEXER + r">>::Error),?\s*>(?=\s*\{)"
    text = re.sub(
        r"\|(?P<inp>\w+):\s*" + INPUT + r",?\s*\|\s*->\s*" + fails,
        r"|\g<inp>: &mut Input<'inp, Ctx>| -> PResult<'inp, \g<out>, Ctx>",
        text,
        flags=re.S,
    )
    window = (
        r"\|\s*(?:mut\s+)?(?P<w>\w+):\s*Peeked<'_,\s*'inp,\s*" + LEXER + r",\s*U\d+>,\s*\w+:\s*EmitterView<'_,\s*'inp,\s*"
        + LEXER + r",\s*Ctx::Emitter>,?\s*\|"
    )
    text = re.sub(window + r"\s*->\s*" + fails, r"|\g<w>: &mut Ahead<'_, 'inp, Ctx>| -> PResult<'inp, \g<out>, Ctx>", text, flags=re.S)
    text = re.sub(window, r"|\g<w>: &mut Ahead<'_, 'inp, Ctx>|", text, flags=re.S)
    return re.sub(INPUT, "&mut Input<'inp, Ctx>", text)


def signatures(text):
    """`fn f<'inp, Ctx>(inp: &mut InputRef<..>) -> Result<T, ()> where ..` over one bound."""

    def one(m):
        name, extra, args, out, where = m["name"], m["extra"] or "", m["args"], m["out"], m["where"]
        rest = re.sub(r"\s*Ctx:\s*ParseContext<'inp,\s*" + LEXER + r">,?", "", where)
        rest = re.sub(
            r"\s*Ctx::Emitter:\s*Emitter<'inp,\s*" + LEXER + r",\s*Error\s*=\s*[^>]*?>[^,{]*,?", "", rest
        )
        rest = re.sub(r"\s*Ctx::Cache:\s*Clone,?", "", rest)
        rest = rest.strip()
        where = f"\nwhere\n  {rest}\n" if rest else " "
        args = re.sub(INPUT, "&mut Input<'inp, Ctx>", args)
        args = LOOK.sub(r"\1: &mut Ahead<'_, 'inp, Ctx>", args)
        out = out.strip()
        got = re.fullmatch(r"Result<(.*),\s*(?:\(\)|\w+|<Ctx::Emitter as Emitter<'inp,\s*" + LEXER + r">>::Error),?\s*>", out, re.S)
        if got:
            out = f"PResult<'inp, {got[1].strip()}, Ctx>"
        cx = cx_of(m["args"] + m["where"])
        error = re.search(r"Error\s*=\s*(\(\)|\w+)", m["where"])
        of = "" if not error or error[1] == "()" else f", {error[1]}"
        return f"fn {name}<'inp, Ctx: {cx}<'inp{of}>{extra}>({args}) -> {out}{where}{{"

    pattern = re.compile(
        r"fn\s+(?P<name>\w+)<'inp,(?:\s*'cx,)?\s*Ctx(?P<extra>(?:,\s*[^>]*?)?)>\s*\((?P<args>[^{]*?)\)\s*->\s*(?P<out>[^{]*?)"
        r"\s*where\s*(?P<where>[^{]*?)\{",
        re.S,
    )
    return pattern.sub(one, text)


def one_context(text):
    """`fn f<'inp>(inp: &mut InputRef<'inp, '_, L, MyContext<'inp>>) -> Result<T, E>`."""
    return re.sub(
        r"\((?P<a>\s*)(?P<inp>\w+):\s*&mut\s+InputRef<\s*'inp,\s*'_,\s*" + LEXER + r",\s*(?P<cx>\w+<'inp>),?\s*>(?P<more>[^{]*?)\)"
        r"\s*->\s*Result<(?P<out>[^{]*),\s*(?:\(\)|\w+)>\s*\{",
        r"(\g<a>\g<inp>: &mut Input<'inp, \g<cx>>\g<more>) -> PResult<'inp, \g<out>, \g<cx>> {",
        text,
        flags=re.S,
    )


def drivers(text):
    # A driver that is a macro of the file's: the file says anew what it does.
    text = re.sub(
        r"(?P<m>\w+)!\(\)\s*\.apply\((?P<f>\w+)\)\s*\.parse_str\((?P<s>[^()]*)\)", r"\g<m>!(\g<f>, \g<s>)", text, flags=re.S
    )
    text = re.sub(
        r"Parser::new\(\)\s*\.apply\((?P<f>[^()]*(?:\([^()]*\)[^()]*)*)\)\s*\.parse_str\((?P<s>[^()]*)\)",
        r"run(\g<f>, \g<s>)",
        text,
        flags=re.S,
    )
    text = re.sub(
        r"Parser::with_parser\((?P<f>[^()]*(?:\([^()]*\)[^()]*)*)\)\s*\.parse_str\((?P<s>[^()]*)\)",
        r"run(\g<f>, \g<s>)",
        text,
        flags=re.S,
    )
    return text


NAMES = [
    (r"\bAny::<[^>]*(?:<[^>]*>)?[^>]*>::(?:new|of)\(\)", "any()"),
    (r"\b(fail|fail_with)::<_, _, ([^,<>]+), _, _>", r"\1::<_, \2, _>"),
    # `accepted` gave an `Option` where one was wanted. That is `opt` now.
    (r"(PResult<'inp, Option<[^{]*?>, Ctx> \{\n\s*\w+)\.accepted\(\)", r"\1.opt()"),
    (r"\bAny::(?:new|of)\(\)", "any()"),
    (r"\.peek_one\(\)", ".peek()"),
    (r"\btokora::combinator::(try_expect|expect)::<(?:[^()]|\(\))*?>\(", r"\1("),
    (r"\(&p\)\.try_parse_input\(inp\)", "p.accepted().spanned().try_parse_input(inp)"),
    (r"\(&p\)\.parse_input\(inp\)", "p.spanned().parse_input(inp)"),
    (r"\.peek_then::<_, U\d+>\(\|(_?\w+), _\w*\| ", r".peek_then(|\1| "),
    (r"\bAny::spanned\(\)", "any().spanned()"),
    (r"\bAny::sliced\(\)", "any().sliced()"),
    (r"\bAny::located\(\)", "any().located()"),
    # A look before a parser: a window and an emitter were handed over, and now it is one value.
    (
        r"\.peek_then::<_, U\d+>\(\|(_?\w+): Peeked<'_, '_, TestLexer<'_>, U\d+>, _\w*\| Err\(\(\)\)\)",
        r".peek_then(|\1| Err(().into()))",
    ),
    (r"\.peek_then::<_, U\d+>\(\|(_?\w+): Peeked<'_, '_, TestLexer<'_>, U\d+>, _\w*\| ", r".peek_then(|\1| "),
    (r"\.(peek_then_try|fold_while|try_fold_while|try_fold_while_with|rfold_while)::<[^()]*?, U\d+>\(", r".\1("),
    (r"\b(while_\w+)::<'_, Ctx>", r"\1"),
    (r"\b(while_\w+)::<Ctx>", r"\1"),
    (r"\bEmpty::new\(\)", "empty()"),
    (r"\bTodo::<([^>]*)>::new\(\)", r"todo::<\1, _>()"),
    (r"\bTodo::new\(\)", "todo()"),
    (r"\.spanned_trimmed\(\)", ".spanned()"),
    (r"\.sliced_trimmed\(\)", ".sliced()"),
    (r"\.located_trimmed\(\)", ".located()"),
    (r"\bcursor: Cursor<'inp, '_, TestLexer<'inp>>", "start: usize"),
    (r"\b_cursor: Cursor<'inp, '_, TestLexer<'inp>>", "_start: usize"),
    (r"\bIdent::parse_except\(inp, (&[^)]*)\)", r"ident_except(\1).parse_input(inp)"),
    (r"\bIdent::try_parse_except\(inp, (&[^)]*)\)", r"ident_except(\1).try_parse_input(inp)"),
    (r"\bIdent::parse\(inp\)", "ident().parse_input(inp)"),
    (r"\bIdent::try_parse\(inp\)", "ident().try_parse_input(inp)"),
    (r"\b(Comma|Semicolon|OpenParen|CloseParen)::parse\(inp\)", r"punct::<\1, _>().parse_input(inp)"),
    (r"\b(Comma|Semicolon|OpenParen|CloseParen)::try_parse\(inp\)", r"punct::<\1, _>().try_parse_input(inp)"),
    (r"(?m)^(?!.*\b(?:assert|matches))(.*)\bErr\((\(\)|TestError|E\w*)\)", r"\1Err(\2.into())"),
    (r"\binp\.is_eoi\(\)", "matches!(inp.is_end(), Ok(true))"),
    (r"\binp\.emitter_ref\(\)", "inp.emitter()"),
    (r"\*cursor\.as_inner\(\)", "start"),
    (r"\*inp\.cursor\(\)\.as_inner\(\)", "inp.offset()"),
    (r"\battempt!\(([^()]*(?:\([^()]*\))?[^()]*)\)", r"attempt!(\1)"),
]


# The deciding functions over a window of one, which each file has a copy of.
WHILE_ONE = re.compile(
    r"\)\s*->\s*(?:PResult<'inp, Action, Ctx>|Result<Action,[^{]*?>)\s*(?:where[^{]*)?\{\s*"
    r"Ok\(match (?P<w>\w+)\.pop_front\(\) \{.*?matches!\(\*\*tok\.data\(\), Token::(?P<kind>\w+)(?:\(_\))?\).*?\n  \}\)\n\}",
    re.S,
)


def decisions(text):
    """`while_num` and its like: a look at the next kind."""

    def one(m):
        return (
            ") -> PResult<'inp, Action, Ctx> {\n"
            f"  Ok(if {m['w']}.next()? == Some(TokenKind::{m['kind']}) {{ Action::Continue }} else {{ Action::Stop }})\n}}"
        )

    return WHILE_ONE.sub(one, text)


def names(text):
    for old, new in NAMES:
        text = re.sub(old, new, text)
    return text


def uses(text):
    """The imports: the module's own, whatever it needs, stands in `support`."""
    text = re.sub(r"\n(?:pub )?use (?:tokora|common|hybrid_arraydeque)(?:::[^;]*)?;", "", text, flags=re.S)
    text = re.sub(r"\nmod common;", "", text)
    text = re.sub(r"#!\[cfg\([^\n]*\)\]\n", "", text)
    text = re.sub(r"#!\[allow\([^\n]*\)\]\n", "", text)
    docs = re.match(r"\s*((?://![^\n]*\n)*)", text)
    return f"{docs[1]}\nuse crate::support::*;\n" + text[docs.end():]


def main():
    old, new = sys.argv[1:3]
    text = open(old, encoding="utf-8").read()
    text = uses(names(decisions(drivers(one_context(closures(signatures(text)))))))
    open(new, "w", encoding="utf-8").write(text)
    seen = {}
    for word in ("InputRef", "ParseContext", "EmitterView", "Peeked", "Parser::", "Cursor<", "Ctx::Emitter"):
        n = len(re.findall(re.escape(word), text))
        if n:
            seen[word] = n
    print(f"{new}: {text.count('#[test]')} tests, left of the old layer: {seen or 'nothing'}")


if __name__ == "__main__":
    main()
