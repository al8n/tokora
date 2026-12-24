#!/usr/bin/env python3
"""Moves tests of today's parsers to `tokora::next`.

    port_tests.py [--all] <old test file> <new module file>

With `--all` every test and helper is moved, also one that names something which the new layer does
not have: the compiler shows it then.

It rewrites what is the same everywhere: signatures over an input and a context, the drivers, and the
names that changed. What it does not know it leaves as it is, so the compiler shows it, and it prints
what it still sees of the old layer.
"""

import re
import sys

LEXER = r"(?:common::)?\w*Lexer<'inp>"
INPUT = r"&mut\s+InputRef<\s*'inp,\s*'_,\s*" + LEXER + r",\s*Ctx,?\s*>"

# A text that is parsed: a literal, which may have parentheses in it, or a name.
TEXT = r"\"(?:[^\"\\]|\\.)*\"|[^()]*"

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


def predicates(where):
    """The parts of a `where` clause: split at the commas that are in no brackets."""
    depth, start, parts = 0, 0, []
    for i, c in enumerate(where):
        if c in "<([":
            depth += 1
        elif c in ")]" or c == ">" and where[i - 1] != "-":
            depth -= 1
        elif c == "," and depth == 0:
            parts.append(where[start:i])
            start = i + 1
    parts.append(where[start:])
    return [part.strip() for part in parts if part.strip()]


# What one bound on the context says now.
CONTEXT = re.compile(r"(?:Ctx|Ctx::Emitter|Ctx::Cache)\s*:|<Ctx::Emitter\s+as\b")


def signatures(text):
    """`fn f<'inp, Ctx>(inp: &mut InputRef<..>) -> Result<T, ()> where ..` over one bound."""

    def one(m):
        name, extra, args, out, where = m["name"], m["extra"] or "", m["args"], m["out"], m["where"]
        rest = ",\n  ".join(part for part in predicates(where) if not CONTEXT.match(part))
        where = f"\nwhere\n  {rest}\n" if rest else " "
        args = re.sub(INPUT, "&mut Input<'inp, Ctx>", args)
        args = LOOK.sub(r"\1: &mut Ahead<'_, 'inp, Ctx>", args)
        out = out.strip()
        got = re.fullmatch(r"Result<(.*),\s*(?:\(\)|\w+|<Ctx::Emitter as Emitter<'inp,\s*" + LEXER + r">>::Error),?\s*>", out, re.S)
        if got:
            out = f"PResult<'inp, {got[1].strip()}, Ctx>"
        cx = cx_of(m["args"] + m["where"])
        error = re.search(r"Error\s*=\s*(\(\)|\w+)", m["where"]) or re.search(r",\s*(\(\)|[A-Z]\w*),?\s*>$", m["out"].strip())
        of = "" if not error or error[1] == "()" else f", {error[1]}"
        if not error and cx == "TestCx" and "Ctx::Emitter as" in m["out"]:
            cx = "AnyCx"
        return f"fn {name}<'inp, Ctx: {cx}<'inp{of}>{extra}>({args}) -> {out}{where}{{"

    pattern = re.compile(
        r"fn\s+(?P<name>\$?\w+|\[<[^>]*>\])<'inp,(?:\s*'cx,)?\s*Ctx(?P<extra>(?:,\s*[^>]*?)?)>\s*\((?P<args>[^{]*?)\)\s*->\s*(?P<out>[^{]*?)"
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


def looks(text):
    """`fn decide<'inp>(peeked: Peeked<..>, _: EmitterView<..>) -> Result<Action, E>`: over any context."""
    return re.sub(
        r"fn (\w+)<'inp>\(\s*(?:mut\s+)?(\w+):\s*Peeked<[^;{]*?>,\s*\w+:\s*EmitterView<[^;{]*?>,?\s*\)\s*->\s*Result<Action,\s*\w+>\s*\{",
        r"fn \1<'inp, Ctx: AnyCx<'inp>>(\2: &mut Ahead<'_, 'inp, Ctx>) -> PResult<'inp, Action, Ctx> {",
        text,
        flags=re.S,
    )


def test_emitter(text):
    """A file whose context has an emitter of its own, which ends the parse with each error."""
    error = re.search(r"type Error = (\w+);", text)
    error = error[1] if error else "()"
    text = re.sub(
        r"&mut\s+InputRef<\s*'inp,\s*'_,\s*" + LEXER + r",\s*ParserContext<'inp,\s*" + LEXER + r",\s*TestEm>,?\s*>",
        f"&mut Input<'inp, Cx<'inp, {error}>>",
        text,
        flags=re.S,
    )
    text = re.sub(
        rf"(&mut Input<'inp, Cx<'inp, {re.escape(error)}>>,?\s*\)\s*->\s*)Result<([^{{]*?),\s*{re.escape(error)}>(\s*\{{)",
        rf"\1PResult<'inp, \2, Cx<'inp, {error}>>\3",
        text,
        flags=re.S,
    )
    return re.sub(
        r"Parser::with_context\(ctx\(\)\)\s*\.apply\((\w+)\)\s*\.parse_str\((" + TEXT + r")\)", r"run(\1, \2)", text, flags=re.S
    )


METHODS = {
    "AtLeast": "at_least",
    "AtMost": "at_most",
    "AllowLeading": "allow_leading",
    "AllowTrailing": "allow_trailing",
    "RequireLeading": "require_leading",
    "RequireTrailing": "require_trailing",
}


def built(text):
    """A repetition put together from the inside out: `AllowLeading::new(AtLeast::new(sep, 2))`."""
    inner = r"(?:\$|\b)[a-z]\w*(?:\.\w+(?:::<[^()]*>)?\([^()]*\))*"
    text = re.sub(r"\bSeparated::new::<(\w+)>\(&mut (\w+)\)", r"\2.separated::<\1>()", text)
    before = None
    while before != text:
        before = text
        for name, method in METHODS.items():
            text = re.sub(rf"\b{name}::new\(\s*({inner}),\s*(\d+),?\s*\)", rf"\1.{method}(\2)", text)
            text = re.sub(rf"\b{name}::new\(\s*({inner}),?\s*\)", rf"\1.{method}()", text)
        text = re.sub(rf"\bBounded::new\(\s*({inner}),\s*(\d+),\s*(\d+),?\s*\)", r"\1.bounded(\3, \2)", text)
        text = re.sub(rf"\bDelimitedBy::<_, ([^()]*?(?:<[^>]*>)?)>::new\(\s*({inner}),?\s*\)", r"\2.delimited::<\1>()", text)
    return text


def spans(text):
    """`With::new(parser, PhantomSpan::PHANTOM)` is `parser.spanned()`."""
    at = 0
    while (at := text.find("With::new(", at)) >= 0:
        open_at = at + len("With::new")
        depth, i = 1, open_at + 1
        while depth:
            depth += {"(": 1, ")": -1}.get(text[i], 0)
            i += 1
        inner = text[open_at + 1 : i - 1].strip().rstrip(",")
        got = re.fullmatch(r"(.*),\s*PhantomSpan::(?:PHANTOM|phantom\(\))", inner, re.S)
        if got:
            text = f"{text[:at]}{got[1]}.spanned(){text[i:]}"
        at += 1
    return text


def own_contexts(old, text):
    """Runs over a context that a function of the file makes: with what kind of emitter?"""
    names = dict(re.findall(r"type (\w+)(?:<'\w+>)? =\s*(ParserContext<[^;]*);", old))
    for m in re.finditer(r"fn (\w+)(?:<'\w+>)?\(\)\s*->\s*([^{]*?)\s*\{\s*ParserContext::new\((\w+)", old):
        name, context, emitter = m[1], m[2], m[3]
        context = names.get(context.split("<")[0], context)
        body = re.search(rf"\nimpl<'inp> Emitter<'inp, [^{{]* for {emitter} \{{\n.*?\n\}}\n", old, re.S)
        run = {"Fatal": "run", "Verbose": "run_verbose", "Silent": "run_silent"}.get(emitter)
        if run is None and body:
            told = re.findall(r"fn emit_\w+\(.*?\n  \}\n", body[0], re.S)
            ends = [bool(re.search(r"\bErr\(", one)) for one in told]
            run = "run" if all(ends) else "run_silent" if not any(ends) else None
        if run and re.search(r",\s*\(\)>$", context.strip()):
            run += "_with_no_memory"
        if run:
            text = re.sub(
                rf"Parser::with_context\({name}\(\)\)\s*\.apply\((?P<f>\$?\w+(?:::<[^()]*>)?|\[<[^>]*>\])\)\s*\.parse_str\((?P<s>" + TEXT + r")\)",
                run + r"(\g<f>, \g<s>)",
                text,
                flags=re.S,
            )
    return text


def drivers(text):
    # A driver that is a macro of the file's: the file says anew what it does.
    text = re.sub(
        r"(?P<m>\w+)!\(\)\s*\.apply\((?P<f>\w+)\)\s*\.parse_str\((?P<s>" + TEXT + r")\)", r"\g<m>!(\g<f>, \g<s>)", text, flags=re.S
    )
    # A context that is made on the spot.
    for emitter, run in (("Fatal", "run"), ("Verbose", "run_verbose"), ("Silent", "run_silent")):
        text = re.sub(
            r"let (\w+)(?::[^=;]*)? =\s*ParserContext::new\(" + emitter + r"(?:::<\w+>)?::new\(\)\);\s*(?P<let>(?:let [^=;]*=\s*)?)"
            r"Parser::with_context\(\1\)\s*\.apply\((?P<f>\w+(?:::<[^()]*>)?)\)\s*\.parse_str\((?P<s>" + TEXT + r")\)",
            r"\g<let>" + run + r"(\g<f>, \g<s>)",
            text,
            flags=re.S,
        )
        text = re.sub(
            r"Parser::with_context\(ParserContext::new\(" + emitter + r"(?:::<\w+>)?::new\(\)\)\)\s*\.apply\((?P<f>\w+(?:::<[^()]*>)?)\)"
            r"\s*\.parse_str\((?P<s>" + TEXT + r")\)",
            run + r"(\g<f>, \g<s>)",
            text,
            flags=re.S,
        )
    for context, run in (("full_ctx|fatal_ctx", "run"), ("verbose_ctx", "run_verbose"), ("recovering_ctx|silent_ctx", "run_silent")):
        text = re.sub(
            r"Parser::with_context\((?:" + context + r")\(\)\)\s*\.apply\((?P<f>\$?\w+(?:::<[^()]*>)?|\[<[^>]*>\])\)\s*\.parse_str\((?P<s>" + TEXT + r")\)",
            run + r"(\g<f>, \g<s>)",
            text,
            flags=re.S,
        )
    text = re.sub(
        r"Parser::new\(\)\s*\.apply\((?P<f>[^()]*(?:\([^()]*\)[^()]*)*)\)\s*\.parse_str\((?P<s>" + TEXT + r")\)",
        r"run(\g<f>, \g<s>)",
        text,
        flags=re.S,
    )
    text = re.sub(
        r"Parser::with_parser\((?P<f>[^()]*(?:\([^()]*\)[^()]*)*)\)\s*\.parse_str\((?P<s>" + TEXT + r")\)",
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
    (r"\binp\.peek_kind\(\)", "inp.peek()"),
    (r"\binp\.descending\(", "inp.descend("),
    (r"\binp\.emit_error\((?:tokora::span::)?Spanned::new\((\w+), ((?:[^()]|\([^()]*\))+)\)\)", r"inp.emit(\1, \2)"),
    (r"\bdrop\(inp\.peek::<U\d+>\(\)\?\)", "inp.peek()?"),
    (r"\.(peek_then_try_choice|peek_then_choice)::<_, U\d+>\(\|(\w+), _\w*\| ", r".\1(|\2| "),
    (r"ParseState<'_, 'inp, '_, \w+Lexer<'inp>, Ctx>", "ParseState<'_, 'inp, Ctx>"),
    (r"\n\s*use tokora::parse::ParseState;", ""),
    (r"\bps\.emitter_ref\(\)", "ps.emitter()"),
    (r"\bps\.slice\(\)", "ps.text()"),
    (r"(\n\s+Err\(\w+::\w+)\)(?=\n\})", r"\1.into())"),
    (r"(inp\.sync_through\(.*?\)\?;\s*Ok\(result)\.map\(", r"\1.ok().map("),
    (r"\b(?:tokora::combinator::)?(try_expect|expect)::<(?:[^()]|\(\))*?>\(", r"\1("),
    (r"let mut (\w+): With<_, Phantom\w+> =\s*With::new\((\w+), Phantom(\w+)::phantom\(\)\);", r"let mut \1 = \2.@\3();"),
    (r"let mut (\w+): With<_, Phantom\w+> = With::new\(\s*(.*?),\s*Phantom(\w+)::phantom\(\),?\s*\);", r"let mut \1 = \2.@\3();"),
    (r"\.@Span\(\)", ".spanned()"),
    (r"\.@Sliced\(\)", ".sliced()"),
    (r"\.@Located\(\)", ".located()"),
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
    (r"\.(peek_then_try|peek_then|fold_while)::<_, U\d+>\(", r".\1("),
    (r"\bEmpty::new\(\)", "empty()"),
    (r"\bTodo::<([^>]*)>::new\(\)", r"todo::<\1, _>()"),
    (r"\bTodo::new\(\)", "todo()"),
    (r"\.spanned_trimmed\(\)", ".spanned()"),
    (r"\.sliced_trimmed\(\)", ".sliced()"),
    (r"\.located_trimmed\(\)", ".located()"),
    (r"\bcursor: Cursor<'inp, '_, TestLexer<'inp>>", "start: usize"),
    (r"\b_cursor: Cursor<'inp, '_, TestLexer<'inp>>", "_start: usize"),
    (r"\b(_?)cursor: (?:tokora::input::)?Cursor<'inp, '_, TestLexer<'inp>>", r"\1start: usize"),
    (r"\bIdent::parse_except\(inp, (&[^)]*)\)", r"ident_except(\1).parse_input(inp)"),
    (r"\bIdent::try_parse_except\(inp, (&[^)]*)\)", r"ident_except(\1).try_parse_input(inp)"),
    (r"\bIdent::parse\(inp\)", "ident().parse_input(inp)"),
    (r"\bIdent::try_parse\(inp\)", "ident().try_parse_input(inp)"),
    (r"\b(Comma|Semicolon|OpenParen|CloseParen)::parse\(inp\)", r"punct::<\1, _>().parse_input(inp)"),
    (r"\b(Comma|Semicolon|OpenParen|CloseParen)::try_parse\(inp\)", r"punct::<\1, _>().try_parse_input(inp)"),
    (r"(?m)^(?![^\n]*\b(?:assert|matches))([^\n]*)\bErr\((\(\)|[A-Z]\w*Error|E\w*|[A-Z]\w*::\w+(?:\(\))?)\)(?!\s*=>)", r"\1Err(\2.into())"),
    (r"\.(\w+_while)::<_, (?:tokora::utils::typenum::)?U\d+>\(", r".\1("),
    (r"\.separated_while::<([^;(]*?), _, U\d+>\(", r".separated_while::<\1, _>("),
    (r"\.emitter_ref\(\)", ".emitter()"),
    (r"assert_eq!\((\w+(?:\.unwrap\(\))?), vec!\[\]\)", r"assert_eq!(\1, Vec::<i64>::new())"),
    (r"<\w+Lexer<'inp> as Lexer<'inp>>::Span", "SimpleSpan"),
    (r"\*inp\.offset\(\)", "inp.offset()"),
    (r"let (\w+) = \*?inp\.cursor\(\)(?:\.clone\(\))?;", r"let \1 = inp.here()?;"),
    (r"\binp\.span_since\(&(\w+)\)", r"inp.since(\1)"),
    (r"\binp\.slice_since\(&(\w+)\)", r"Some(inp.text_since(&\1))"),
    (r"\binp\.is_eoi\(\)", "matches!(inp.is_end(), Ok(true))"),
    (r"\binp\.emitter_ref\(\)", "inp.emitter()"),
    (r"\*cursor\.as_inner\(\)", "start"),
    (r"\*inp\.cursor\(\)\.as_inner\(\)", "inp.offset()"),
    (r"\battempt!\(([^()]*(?:\([^()]*\))?[^()]*)\)", r"attempt!(\1)"),
]


# The deciding functions over a window of one, which each file has a copy of.
WHILE_ONE = re.compile(
    r"\)\s*->\s*(?:PResult<'inp, Action, Ctx>|Result<Action,[^{]*?>)\s*(?:where[^{]*)?\{\s*"
    r"Ok\(match (?P<w>\w+)\.pop_front\(\) \{(?:(?!\n\}).)*?matches!\(\*\*tok\.data\(\), Token::(?P<kind>\w+)(?:\(_\))?\).*?\n  \}\)\n\}",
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


KINDS = {
    "comma": "Comma",
    "semicolon": "Semi",
    "plus": "Plus",
    "minus": "Minus",
    "hyphen": "Minus",
    "asterisk": "Star",
    "slash": "Slash",
    "equal": "Eq",
    "open_paren": "LParen",
    "close_paren": "RParen",
    "open_bracket": "LBracket",
    "close_bracket": "RBracket",
    "open_brace": "LBrace",
    "close_brace": "RBrace",
    "open_angle": "LAngle",
    "close_angle": "RAngle",
}


def accepted(text):
    """A place asked of a parser that may decline: it keeps the attempt, by name."""
    text = re.sub(r"(let mut \w+): With<_, Phantom\w+> =", r"\1 =", text)
    for m in re.finditer(r"let (\w+) =\s*try_expect\(", text):
        text = re.sub(rf"=\s*{m[1]}\.(sliced|located|spanned)\(\);", rf"= {m[1]}.accepted().\1();", text)
        text = re.sub(rf"\(&{m[1]}\)\.try_parse_input\(inp\)", f"{m[1]}.accepted().spanned().try_parse_input(inp)", text)
    return text


def closed_looks(text):
    """A look that is a closure in a function over one context: it is over the same."""

    def one(m):
        context = re.search(r"inp: &mut Input<'inp,\s*(.*?)>,?\s*\)\s*->", m[0], re.S)
        if not context:
            return m[0]
        cx = context[1]
        return re.sub(
            r"\|\s*(?:mut\s+)?(\w+):\s*Peeked<[^|]*?>,\s*\w+:\s*EmitterView<[^|]*\|\s*->\s*Result<Action,\s*(\w+)>",
            lambda look: f"|{look[1]}: &mut Ahead<'_, 'inp, {cx}>| -> Result<Action, Failure<{look[2]}>>",
            m[0],
            flags=re.S,
        )

    return re.sub(r"\n#\[test\]\n.*?\n\}\n", one, text, flags=re.S)


def errors(text):
    """The conversions of a file's own error: which separator it is stands in the type now."""
    text = re.sub(
        r"impl<'a, T, (\w+): Clone, S, Lang: \?Sized> From<SeparatedError<'a, T, \1, S, Lang>>",
        r"impl<'a, T, \1: Clone, S, At: Edge, Lang: ?Sized> From<UnexpectedSeparator<'a, T, \1, S, At, Lang>>",
        text,
    )
    # The end of the text says which kinds were wanted there.
    text = re.sub(
        r"impl From<UnexpectedEot> for (\w+) \{\n  fn from\((\w+): UnexpectedEot\)",
        r"impl From<UnexpectedEot<usize, (), TokenKind>> for \1 {\n  fn from(\2: UnexpectedEot<usize, (), TokenKind>)",
        text,
    )
    text = re.sub(r"(\w+): SeparatedError<'a, T, (\w+), S, Lang>", r"\1: UnexpectedSeparator<'a, T, \2, S, At, Lang>", text)
    text = re.sub(
        r"impl<'a, (\w+): Clone, (\w), Lang: \?Sized> From<MissingToken<'a, \1, \2, Lang>>",
        r"impl<'a, \1: Clone, \2, At: Position, Lang: ?Sized> From<MissingSeparator<'a, \1, \2, At, Lang>>",
        text,
    )
    return re.sub(r"(\w+): MissingToken<'a, (\w+), (\w), Lang>", r"\1: MissingSeparator<'a, \2, \3, At, Lang>", text)


def arguments(text, start):
    """The arguments of the brackets that open at `start`, and where they close."""
    depth, i = 1, start + 1
    while depth:
        depth += {"<": 1, ">": -1}.get(text[i], 0) if text[i - 1] != "-" else 0
        i += 1
    return predicates(text[start + 1 : i - 1]), i


def inputs(text):
    """An input that is still spelled out: its lexer stands in its context."""
    names = dict(re.findall(r"type (\w+)<'\w+> =\s*ParserContext<'\w+, \w+<'\w+>, (\w+)", text))
    at = 0
    while (at := text.find("InputRef<", at)) >= 0:
        parts, end = arguments(text, at + len("InputRef"))
        if len(parts) != 4:
            at = end
            continue
        # What it gives fails with a stop, too.
        error = re.match(r"ParserContext<.*Lexer<'\w+>, (\w+)", parts[3], re.S)
        error = error[1] if error else names.get(parts[3].split("<")[0])
        tail = text[end:]
        if error:
            tail = re.sub(
                rf"^(,?\s*[)|]\s*->\s*)Result<([^{{]*?),\s*{error},?\s*>(\s*\{{)", rf"\1Result<\2, Failure<{error}>>\3", tail, count=1, flags=re.S
            )
        text = f"{text[:at]}Input<{parts[0]}, {parts[3]}>{tail}"
    return text


def contexts(text):
    """Names for a context: its error stands beside its emitter."""
    text = re.sub(r"ParserContext<('\w+), (\w+)<\1>, Fatal<(\w+)>>", r"ParserContext<\1, \2<\1>, \3>", text)
    text = re.sub(r"ParserContext<('\w+), (\w+)<\1>, Fatal<(\w+)>, \(\)>", r"ParserContext<\1, \2<\1>, \3, Fatal, (), ()>", text)
    text = re.sub(r"ParserContext<('\w+), (\w+)<\1>, Silent<(\w+)>>", r"ParserContext<\1, \2<\1>, \3, Silent>", text)
    text = re.sub(r"ParserContext<('\w+), (\w+)<\1>, Verbose<(\w+)>, \(\)>", r"ParserContext<\1, \2<\1>, \3, Verbose<\3>, (), ()>", text)
    return re.sub(r"ParserContext<('\w+), (\w+)<\1>, Verbose<(\w+)>>", r"ParserContext<\1, \2<\1>, \3, Verbose<\3>>", text)


def names(text):
    for old, new in NAMES:
        text = re.sub(old, new, text, flags=re.S)
    door = "|".join(KINDS)
    text = re.sub(rf"\binp\.try_expect_({door})\(\)", lambda m: f"inp.eat(TokenKind::{KINDS[m[1]]})", text)
    return re.sub(rf"\binp\.expect_({door})\(\)", lambda m: f"inp.expect(TokenKind::{KINDS[m[1]]})", text)


def uses(text):
    """The imports: the module's own, whatever it needs, stands in `support`."""
    text = re.sub(
        r"\n(?:#\[cfg[^\n]*\]\n)?(?:pub )?use (?:tokora|common|hybrid_arraydeque)(?:::[^;]*)?;", "", text, flags=re.S
    )
    text = re.sub(r"\nmod common;", "", text)
    inner = r"\n +use tokora::\{(?:\s*(?:Emitter|InputRef|Parse|ParseContext|Parser|ParserContext|ParseInput|TryParseInput),?)+\s*\};\n"
    text = re.sub(inner, "\n", text)
    text = re.sub(r"#!\[cfg\(.*?\)\]\n", "", text, count=1, flags=re.S)
    text = re.sub(r"#!\[allow\([^\n]*\)\]\n", "", text)
    docs = re.match(r"\s*((?://![^\n]*\n)*)", text)
    return f"{docs[1]}\nuse crate::support::*;\n" + text[docs.end():]


# What a later step of the stack brings.
LATER = re.compile(r"with_parser::<|parse::Parser<|\.node\(|Cst|cst_|\bwith_cache\(|DefaultCache")


# What ends with its cause: nobody takes tokens out of a cache.
GONE = re.compile(r"consume_(?:cached|all_cached)|SeparatedEmitter(?:::|<'_, \w+<'_>>>::)|<&mut \w*Emitter as|= &mut emitter;|\.cache\(\)|\binp\.lexer\(\)|\.(?:span|slice)_(?:from|range)\(|= inp\.span\(\);|Ok\(inp\.slice\(\)\)|Silent<\(\)>")


def without_later(text):
    """Leaves out the tests of what the new layer does not have (yet), and says which."""
    left, gone_tests = [], []

    def one(m):
        for pattern, names in ((LATER, left), (GONE, gone_tests)):
            if pattern.search(m[0]):
                names.append(m["name"])
                return ""
        return m[0]

    head = r"\n(?:///[^\n]*\n)*+(?:#\[[^\n]*\]\n)*#\[test\]\n(?:#\[[^\n]*\]\n)*"
    text = re.sub(head + r"fn (?P<name>\w+)\(\)[^\n]*\{\n.*?\n\}\n", one, text, flags=re.S)
    # Helpers of those tests, and impls of the conversions and emitters that are gone.
    gone = re.compile(r"(?m)" + LATER.pattern + r"|FromUnclosed|^struct \w*Emitter;|\w+Context::new\(|with_context|(?:verbose|full|fatal|recovering|silent)_ctx|emit_lexer_error|emit_full_container|FullEmitter|TestEm")
    # An emitter of the file's own, and a name for several bounds on one.
    emitter = re.compile(r"(?:(?:///|//|#\[)[^\n]*\n)*+(?:impl|trait)\b[^{]*(?:Emitter<'inp, |\bfor \w*Emitter\b)")
    item = re.compile(
        r"(?<=\n)(?:(?:///|//|#\[)[^\n]*\n)*+"
        r"(?:(?:struct|enum) [^\n{]*;\n|(?:type|const) [^;]*;\n"
        r"|(?:(?:fn|impl|enum|struct|trait)\b|macro_rules!)[^\n]*\n(?:(?!\}\n)[^\n]*\n)*?\}\n)"
    )
    ends = lambda one: (gone.search(one) or emitter.match(one)) and "#[test]" not in one
    text = item.sub(lambda m: "" if ends(m[0]) else m[0], text)
    return text, left, gone_tests


def token_folds(text):
    """The folds of `Input::pratt`: they had a view of the emitter, and are handed the input."""

    def one(m):
        args = re.sub(
            r"(\w+):\s*EmitterView<'_,\s*'inp,\s*" + LEXER + r",\s*\w+>", r"\1: &mut Input<'inp, Ctx>", m["args"], flags=re.S
        )
        of = "" if m["error"] == "()" else f", {m['error']}"
        return f"fn {m['name']}<'inp, Ctx: {cx_of(m['args'])}<'inp{of}>>({args}) -> PResult<'inp, {m['out']}, Ctx> {{"

    return re.sub(
        r"fn (?P<name>\w+)<'inp, E>\((?P<args>[^{]*?EmitterView<[^{]*?)\)\s*->\s*Result<(?P<out>[^{]*?),\s*(?P<error>\w+|\(\))>\s*\{",
        one,
        text,
        flags=re.S,
    )


def expressions(text):
    """What the tests of expressions say the same way in several files."""
    # What one token tells: the concrete type stands for the alias over the old lexer.
    text = re.sub(
        r"UnexpectedTokenOf<'inp, TestLexer<'inp>>", "UnexpectedToken<'inp, Token, TokenKind, SimpleSpan>", text
    )
    # A window that is only filled, so that the parse finds it full.
    text = re.sub(r"let _ = inp\.peek::<(?:\w+::)*U(\d+)>\(\)\?;", r"let _ = inp.kinds::<\1>()?;", text)
    text = re.sub(r"\binp\.span\(\)\.end\(\)", "inp.offset()", text)
    text = text.replace("tokora::lexer::LogosLexer", "LogosLexer")
    # The shared test module is the binary's now.
    text = re.sub(r"(?<![\w:])common::(?=\w)", "crate::common::", text)
    # The folds of `Input::pratt` are generic over the context, no longer over the emitter.
    text = re.sub(r"\b(\w*fold_\w+)::<(?:Ctx::Emitter|Verbose<\w+>)>", r"\1::<_>", text)
    # The width of that window was a type: its import has no user left.
    text = re.sub(
        r"\n[ \t]*use (?:hybrid_arraydeque|tokora::utils)::typenum::U(\d+);((?:\n[ \t]*//[^\n]*)*\n[ \t]*let _ = inp\.kinds::<\1>\(\)\?;)",
        r"\2",
        text,
    )
    return text


def tables(text):
    """`Input::pratt` takes its table and its powers first now, and the modules of one binary need a
    table each for the token that they share."""
    text = re.sub(r"\b(pratt(?:_with_min_precedence)?)::<_, _, _, (\w+), (\w+)>", r"\1::<\2, \3, _, _, _>", text)
    if not re.search(r"impl PrattToken<'_, i64, \w+> for Token\b", text):
        return text
    text = re.sub(r"(impl PrattToken<'_, )i64(, \w+> for \w+\b)", r"\1Table\2", text)
    text = re.sub(r"\b(pratt(?:_with_min_precedence)?)::<i64, ", r"\1::<Table, ", text)
    return re.sub(
        r"(?m)^(?=(?:(?://|#\[)[^\n]*\n)*+impl PrattToken<'_, Table)",
        "/// The table of this module's tokens. The modules are one binary, so each has its own.\npub struct Table;\n\n",
        text,
        count=1,
    )


def carried(text):
    """A parse whose result is carried out as a value: it fails with the test's own error, as it
    did. A stop goes into that error by `From<Halt>`, which the file says by hand."""
    text = re.sub(
        r"(-> PResult<'inp, Result<[^{]*?\{\n  Ok\((?:(?!\n\}\n).)*?\.parse_input\(inp\))(,?\n  \)\n\}\n)",
        r"\1.map_err(Failure::into_error)\2",
        text,
        flags=re.S,
    )
    text = re.sub(
        r"(-> PResult<'inp, Result<[^{]*?\{\n  Ok\(pratt\([^\n]*?\.parse_input\(inp\))(\)\n\}\n)",
        r"\1.map_err(Failure::into_error)\2",
        text,
        flags=re.S,
    )
    # A look at what the error is, in a `match` over the parse.
    text = re.sub(r"(?m)^(\s*)Err\((\w+::\w+ \{[^}\n]*\})\) =>", r"\1Err(Failure::Error(\2)) =>", text)
    return re.sub(r"\bErr\((\w+)\) => Ok\(Err\(\1\)\)", r"Err(\1) => Ok(Err(\1.into_error()))", text)


def limits(text):
    """A file with a `limited(levels)` context parses under `Limits`, and a stop is an error of the
    test's type there, by `From<Halt>`, as a refused level was one of the grammar's."""
    if not re.search(r"\bfn limited\b", text):
        return text

    def one(m):
        levels = m["levels"] or "Limits::DEFAULT.levels"
        return f"run_limited({levels}, {m['f']}, {m['s']})"

    return re.sub(
        r"Parser::with_context\((?:limited\((?P<levels>[^()]*)\)|(?:fatal|unit)_ctx\(\))\)\s*\.apply\((?P<f>\w+(?:::<[^()]*>)?)\)"
        r"\s*\.parse_str\((?P<s>" + TEXT + r")\)",
        one,
        text,
        flags=re.S,
    )


def unclosed(text):
    """The conversion of a pair without its closing mark, which a file wrote for the old emitters."""
    return re.sub(
        r"(?:(?://|#\[)[^\n]*\n)*+impl<'inp, L, Lang: \?Sized> (?:tokora::emitter::)?FromUnclosed<'inp, L, Lang> for \w+\n.*?\n\}\n\n?",
        "",
        text,
        flags=re.S,
    )


def main():
    argv = [a for a in sys.argv[1:] if a != "--all"]
    old, new = argv[:2]
    text = open(old, encoding="utf-8").read()
    text = drivers(built(spans(own_contexts(text, limits(test_emitter(text))))))
    left, gone = [], []
    if "--all" in sys.argv:
        text = unclosed(text)
    else:
        text, left, gone = without_later(text)
    text = tables(expressions(token_folds(text)))
    if "--all" in sys.argv:
        text = carried(text)
    text = uses(accepted(names(closed_looks(errors(inputs(contexts(decisions(one_context(closures(looks(signatures(text))))))))))))
    open(new, "w", encoding="utf-8").write(text)
    seen = {}
    for word in ("InputRef", "ParseContext", "EmitterView", "Peeked", "Parser::", "Cursor<", "Ctx::Emitter"):
        n = len(re.findall(re.escape(word), text))
        if n:
            seen[word] = n
    print(f"{new}: {text.count('#[test]')} tests, left of the old layer: {seen or 'nothing'}")
    if left:
        print(f"  for a later step: {', '.join(left)}")
    if gone:
        print(f"  gone with their cause: {', '.join(gone)}")


if __name__ == "__main__":
    main()
