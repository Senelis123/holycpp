// parse.HC - a parser for a subset of HolyC, over the token stream from lex.HC.
//
// The tree is a flat array of nodes and every child is an index into that array, so the
// whole parse is one block of records with no pointers to walk and nothing to free
// individually. A node carries what it needs: a kind, an operator byte, the name or
// number it names, and the index of its first child, with each child pointing at its
// next sibling.
//
// This is not the compiler's parser. It covers the statements and expressions the
// examples are written in: functions, blocks, if/else, while, for, return, declarations,
// calls, indexing, member access and the C operator precedence ladder. A file outside
// that subset reports the line it stopped on instead of a tree, and `parse_check.py`
// counts what the two parsers agree about.
#ifndef HC_PARSE_HC
#define HC_PARSE_HC
#include "lex.HC"
#include "vec.HC"

#define ND_PROGRAM 1
#define ND_FUNC 2
#define ND_BLOCK 3
#define ND_IF 4
#define ND_WHILE 5
#define ND_FOR 6
#define ND_RETURN 7
#define ND_DECL 8
#define ND_EXPR 9
#define ND_ASSIGN 10
#define ND_BINARY 11
#define ND_UNARY 12
#define ND_CALL 13
#define ND_INDEX 14
#define ND_MEMBER 15
#define ND_IDENT 16
#define ND_NUMBER 17
#define ND_FLOAT 18
#define ND_STRING 19
#define ND_CHAR 20
#define ND_EMPTY 21
#define ND_SWITCH 22
#define ND_DOWHILE 23
#define ND_CASE 24
#define ND_BREAK 25
#define ND_CONTINUE 26
#define ND_GOTO 27
#define ND_LABEL 28
#define ND_TRY 29

class ParseNode
{
  I64 kind;
  I64 op;
  I64 child;
  I64 last;
  I64 next;
  I64 a;
  I64 b;
};

class Parser
{
  Lexer lx;
  Token tok;
  I64 errors;
  I64 error_line;
  RVec nodes;
  U8 *src;
};

U8 *NodeKindName(I64 kind)
{
  if (kind == ND_PROGRAM)
    return "program";
  if (kind == ND_FUNC)
    return "func";
  if (kind == ND_BLOCK)
    return "block";
  if (kind == ND_IF)
    return "if";
  if (kind == ND_WHILE)
    return "while";
  if (kind == ND_FOR)
    return "for";
  if (kind == ND_RETURN)
    return "return";
  if (kind == ND_DECL)
    return "decl";
  if (kind == ND_EXPR)
    return "expr";
  if (kind == ND_ASSIGN)
    return "assign";
  if (kind == ND_BINARY)
    return "binary";
  if (kind == ND_UNARY)
    return "unary";
  if (kind == ND_CALL)
    return "call";
  if (kind == ND_INDEX)
    return "index";
  if (kind == ND_MEMBER)
    return "member";
  if (kind == ND_IDENT)
    return "ident";
  if (kind == ND_NUMBER)
    return "number";
  if (kind == ND_FLOAT)
    return "float";
  if (kind == ND_STRING)
    return "string";
  if (kind == ND_CHAR)
    return "char";
  if (kind == ND_EMPTY)
    return "empty";
  if (kind == ND_SWITCH)
    return "switch";
  if (kind == ND_DOWHILE)
    return "dowhile";
  if (kind == ND_CASE)
    return "case";
  if (kind == ND_BREAK)
    return "break";
  if (kind == ND_CONTINUE)
    return "continue";
  if (kind == ND_GOTO)
    return "goto";
  if (kind == ND_LABEL)
    return "label";
  if (kind == ND_TRY)
    return "try";
  return "?";
}

// A type name: the built-in spellings plus any identifier followed by another, which is
// how `CDoc *doc` and `U8 *src` start. The parser does not resolve types; it only needs
// to know where one ends.
I64 ParseIsTypeWord(U8 *text)
{
  if (StrCmp(text, "I64") == 0 || StrCmp(text, "U8") == 0 || StrCmp(text, "U0") == 0)
    return 1;
  if (StrCmp(text, "I32") == 0 || StrCmp(text, "U32") == 0 || StrCmp(text, "I16") == 0)
    return 1;
  if (StrCmp(text, "U16") == 0 || StrCmp(text, "I8") == 0 || StrCmp(text, "F64") == 0)
    return 1;
  if (StrCmp(text, "F32") == 0 || StrCmp(text, "Bool") == 0 || StrCmp(text, "U64") == 0)
    return 1;
  return 0;
}

// The node vector is the only storage a parse owns, so freeing it leaves the Parser ready
// to be initialised again for another file.
U0 ParseFree(Parser *p)
{
  RVecFree(&p->nodes);
}

U0 ParseInit(Parser *p, U8 *src)
{
  LexInit(&p->lx, src);
  p->src = src;
  p->errors = 0;
  p->error_line = 0;
  RVecInit(&p->nodes, 64, sizeof(ParseNode));
  LexNext(&p->lx, &p->tok);
}

U8 *ParseText(Parser *p, Token *t, U8 *buf, I64 cap)
{
  return LexLexeme(buf, cap, p->src, t);
}

U0 ParseNext(Parser *p)
{
  LexNext(&p->lx, &p->tok);
}

I64 ParseNew(Parser *p, I64 kind, I64 op, I64 a, I64 b)
{
  ParseNode n;
  n.kind = kind;
  n.op = op;
  n.child = -1;
  n.last = -1;
  n.next = -1;
  n.a = a;
  n.b = b;
  RVecPush(&p->nodes, (U8 *)&n);
  return RVecLen(&p->nodes) - 1;
}

U0 ParseAddChild(Parser *p, I64 parent, I64 child)
{
  ParseNode *pn;
  ParseNode *cn;
  if (parent < 0 || child < 0)
    return;
  pn = (ParseNode *)RVecGet(&p->nodes, parent);
  cn = (ParseNode *)RVecGet(&p->nodes, child);
  cn->next = -1;
  if (pn->child < 0) {
    pn->child = child;
  } else {
    ((ParseNode *)RVecGet(&p->nodes, pn->last))->next = child;
  }
  pn->last = child;
}

U0 ParseError(Parser *p, U8 *what)
{
  if (p->errors == 0) {
    p->error_line = p->tok.line;
    "parse error at line %d: %s\n", p->tok.line, what;
  }
  p->errors = p->errors + 1;
}

I64 ParseAtKind(Parser *p, I64 kind)
{
  if (p->tok.kind == kind)
    return 1;
  return 0;
}

// A one-character operator. `+` is not `++` and `<` is not `<=`, so the length is part
// of the test: a level of the precedence ladder that accepted the first character of a
// longer operator would read `i++` as `i + (+...)`.
I64 ParseAtOp(Parser *p, I64 ch)
{
  if (p->tok.kind != TK_PUNCT || p->tok.len != 1)
    return 0;
  if (p->src[p->tok.start] != ch)
    return 0;
  return 1;
}

I64 ParseAtOp2(Parser *p, I64 a, I64 b)
{
  if (p->tok.kind != TK_PUNCT || p->tok.len != 2)
    return 0;
  if (p->src[p->tok.start] != a || p->src[p->tok.start + 1] != b)
    return 0;
  return 1;
}

I64 ParseEatOp(Parser *p, I64 ch)
{
  if (!ParseAtOp(p, ch))
    return 0;
  ParseNext(p);
  return 1;
}

I64 ParseExpectOp(Parser *p, I64 ch, U8 *what)
{
  if (ParseEatOp(p, ch))
    return 1;
  ParseError(p, what);
  return 0;
}

// ---- expressions -----------------------------------------------------------------

I64 ParseExpr(Parser *p);

I64 ParsePrimary(Parser *p)
{
  I64 index;
  I64 node;
  U8 text[64];
  U8 word[64];
  if (p->tok.kind == TK_NUMBER) {
    index = ParseNew(p, ND_NUMBER, 0, p->tok.start, p->tok.len);
    ((ParseNode *)RVecGet(&p->nodes, index))->a = p->tok.value;
    ParseNext(p);
    return index;
  }
  if (p->tok.kind == TK_FLOAT) {
    index = ParseNew(p, ND_FLOAT, 0, p->tok.start, p->tok.len);
    ParseNext(p);
    return index;
  }
  if (p->tok.kind == TK_STRING) {
    index = ParseNew(p, ND_STRING, 0, p->tok.start, p->tok.len);
    ParseNext(p);
    return index;
  }
  if (p->tok.kind == TK_CHAR) {
    index = ParseNew(p, ND_CHAR, 0, p->tok.start, p->tok.len);
    ((ParseNode *)RVecGet(&p->nodes, index))->a = p->tok.value;
    ParseNext(p);
    return index;
  }
  if (p->tok.kind == TK_IDENT || p->tok.kind == TK_KEYWORD) {
    index = ParseNew(p, ND_IDENT, 0, p->tok.start, p->tok.len);
    ParseNext(p);
    return index;
  }
  if (ParseEatOp(p, '(')) {
    // `(U8)a` is a cast. Only the built-in spellings are read this way: a user type
    // name would make `(x)` ambiguous with a parenthesised expression.
    if (p->tok.kind == TK_IDENT || p->tok.kind == TK_KEYWORD) {
      ParseText(p, &p->tok, word, 64);
      if (ParseIsTypeWord(word) || ParseCastLooksUserType(p)) {
        ParseNext(p);
        while (ParseAtOp(p, '*'))
          ParseNext(p);
        if (ParseAtOp(p, ')')) {
          ParseNext(p);
          // `ptr(I64 *)` passes a type as an argument and has nothing after the cast.
          if (ParseAtOp(p, ',') || ParseAtOp(p, ')') || ParseAtOp(p, ';') || ParseAtOp2(p, '+', '+') || ParseAtOp2(p, '-', '-'))
            return ParseNew(p, ND_EMPTY, 0, 0, 0);
          index = ParseNew(p, ND_UNARY, 'c', 0, 0);
          ParseAddChild(p, index, ParseUnary(p));
          return index;
        }
        ParseError(p, "expected ) after a cast");
        return ParseNew(p, ND_EMPTY, 0, 0, 0);
      }
    }
    index = ParseExpr(p);
    // `(a, b)` is a comma expression: the value is the last one, and the compiler reads it, so
    // the tree keeps every operand rather than only the last.
    while (ParseAtOp(p, ',')) {
      ParseNext(p);
      node = ParseNew(p, ND_BINARY, ',', 0, 0);
      ParseAddChild(p, node, index);
      ParseAddChild(p, node, ParseExpr(p));
      index = node;
    }
    ParseExpectOp(p, ')', "expected )");
    return index;
  }
  ParseError(p, "expected an expression");
  ParseNext(p);
  return ParseNew(p, ND_EMPTY, 0, 0, 0);
}

// `ptr(I64 *)` passes a type where a value would go: a type name, its stars, and then the
// close of the argument list or a comma. It is not a cast, because nothing inside the
// call follows it, and the cast reader would take the `)` that belongs to the call.
I64 ParseTypeArgAhead(Parser *p)
{
  Lexer lx;
  Token t;
  U8 word[64];
  if (p->tok.kind != TK_IDENT && p->tok.kind != TK_KEYWORD)
    return 0;
  ParseText(p, &p->tok, word, 64);
  if (!ParseIsTypeWord(word) && !ParseCastLooksUserType(p))
    return 0;
  lx = p->lx;
  t = p->tok;
  LexNext(&lx, &t);
  while (t.kind == TK_PUNCT && t.len == 1 && p->src[t.start] == '*')
    LexNext(&lx, &t);
  if (t.kind != TK_PUNCT || t.len != 1)
    return 0;
  if (p->src[t.start] == ')' || p->src[t.start] == ',')
    return 1;
  return 0;
}

I64 ParseArgs(Parser *p, I64 call)
{
  if (ParseAtOp(p, ')')) {
    ParseNext(p);
    return call;
  }
  while (1) {
    // `Total(0,,2)` leaves the middle argument out; HolyC calls that a hole.
    if (ParseAtOp(p, ',')) {
      ParseAddChild(p, call, ParseNew(p, ND_EMPTY, 0, 0, 0));
    } else if (ParseTypeArgAhead(p)) {
      // Consume the type and its stars, and leave the `)` for the call to close on.
      ParseNext(p);
      while (ParseAtOp(p, '*'))
        ParseNext(p);
      ParseAddChild(p, call, ParseNew(p, ND_EMPTY, 0, 0, 0));
    } else {
      ParseAddChild(p, call, ParseExpr(p));
    }
    if (!ParseEatOp(p, ','))
      break;
  }
  ParseExpectOp(p, ')', "expected ) after arguments");
  return call;
}

I64 ParsePostfix(Parser *p)
{
  I64 index;
  I64 node;
  I64 op;
  index = ParsePrimary(p);
  while (1) {
    if (ParseAtOp(p, '(')) {
      ParseNext(p);
      node = ParseNew(p, ND_CALL, 0, 0, 0);
      ParseAddChild(p, node, index);
      ParseArgs(p, node);
      index = node;
      continue;
    }
    if (ParseAtOp(p, '[')) {
      ParseNext(p);
      node = ParseNew(p, ND_INDEX, 0, 0, 0);
      ParseAddChild(p, node, index);
      ParseAddChild(p, node, ParseExpr(p));
      ParseExpectOp(p, ']', "expected ]");
      index = node;
      continue;
    }
    if (ParseAtOp2(p, '+', '+') || ParseAtOp2(p, '-', '-')) {
      node = ParseNew(p, ND_UNARY, p->src[p->tok.start], 0, 0);
      ParseAddChild(p, node, index);
      ParseNext(p);
      index = node;
      continue;
    }
    if (ParseAtOp2(p, '-', '>') || ParseAtOp(p, '.')) {
      op = p->src[p->tok.start];
      ParseNext(p);
      node = ParseNew(p, ND_MEMBER, op, 0, 0);
      ParseAddChild(p, node, index);
      if (p->tok.kind == TK_IDENT || p->tok.kind == TK_KEYWORD) {
        ParseAddChild(p, node, ParseNew(p, ND_IDENT, 0, p->tok.start, p->tok.len));
        ParseNext(p);
      } else {
        ParseError(p, "expected a field name");
      }
      index = node;
      continue;
    }
    break;
  }
  return index;
}

I64 ParseUnary(Parser *p)
{
  I64 index;
  if (ParseAtOp2(p, '+', '+') || ParseAtOp2(p, '-', '-')) {
    index = ParseNew(p, ND_UNARY, p->src[p->tok.start], 0, 0);
    ParseNext(p);
    ParseAddChild(p, index, ParseUnary(p));
    return index;
  }
  if (ParseAtOp(p, '-') || ParseAtOp(p, '!') || ParseAtOp(p, '*') || ParseAtOp(p, '&') || ParseAtOp(p, '~')) {
    index = ParseNew(p, ND_UNARY, p->src[p->tok.start], 0, 0);
    ParseNext(p);
    ParseAddChild(p, index, ParseUnary(p));
    return index;
  }
  return ParsePostfix(p);
}

I64 ParseMul(Parser *p)
{
  I64 index;
  I64 right;
  I64 op;
  I64 node;
  index = ParseUnary(p);
  while (ParseAtOp(p, '*') || ParseAtOp(p, '/') || ParseAtOp(p, '%') || ParseAtOp(p, '`')) {
    op = p->src[p->tok.start];
    ParseNext(p);
    right = ParseUnary(p);
    node = ParseNew(p, ND_BINARY, op, 0, 0);
    ParseAddChild(p, node, index);
    ParseAddChild(p, node, right);
    index = node;
  }
  return index;
}

I64 ParseAdd(Parser *p)
{
  I64 index;
  I64 right;
  I64 op;
  I64 node;
  index = ParseMul(p);
  while (ParseAtOp(p, '+') || ParseAtOp(p, '-')) {
    op = p->src[p->tok.start];
    ParseNext(p);
    right = ParseMul(p);
    node = ParseNew(p, ND_BINARY, op, 0, 0);
    ParseAddChild(p, node, index);
    ParseAddChild(p, node, right);
    index = node;
  }
  return index;
}

I64 ParseRel(Parser *p)
{
  I64 index;
  I64 right;
  I64 op;
  I64 node;
  index = ParseShift(p);
  while (ParseAtOp(p, '<') || ParseAtOp(p, '>')) {
    op = p->src[p->tok.start];
    ParseNext(p);
    right = ParseShift(p);
    node = ParseNew(p, ND_BINARY, op, 0, 0);
    ParseAddChild(p, node, index);
    ParseAddChild(p, node, right);
    index = node;
  }
  return index;
}

I64 ParseShift(Parser *p)
{
  I64 index;
  I64 right;
  I64 op;
  I64 node;
  index = ParseAdd(p);
  while (ParseAtOp2(p, '<', '<') || ParseAtOp2(p, '>', '>')) {
    op = p->src[p->tok.start];
    ParseNext(p);
    right = ParseAdd(p);
    node = ParseNew(p, ND_BINARY, op, 0, 0);
    ParseAddChild(p, node, index);
    ParseAddChild(p, node, right);
    index = node;
  }
  return index;
}

I64 ParseBitAnd(Parser *p)
{
  I64 index;
  I64 right;
  I64 node;
  index = ParseEq(p);
  while (ParseAtOp(p, '&')) {
    ParseNext(p);
    right = ParseBitOr(p);
    node = ParseNew(p, ND_BINARY, '&', 0, 0);
    ParseAddChild(p, node, index);
    ParseAddChild(p, node, right);
    index = node;
  }
  return index;
}

I64 ParseBitXor(Parser *p)
{
  I64 index;
  I64 right;
  I64 node;
  index = ParseBitAnd(p);
  while (ParseAtOp(p, '^')) {
    ParseNext(p);
    right = ParseBitAnd(p);
    node = ParseNew(p, ND_BINARY, '^', 0, 0);
    ParseAddChild(p, node, index);
    ParseAddChild(p, node, right);
    index = node;
  }
  return index;
}

I64 ParseBitOr(Parser *p)
{
  I64 index;
  I64 right;
  I64 node;
  index = ParseBitXor(p);
  while (ParseAtOp(p, '|')) {
    ParseNext(p);
    right = ParseBitXor(p);
    node = ParseNew(p, ND_BINARY, '|', 0, 0);
    ParseAddChild(p, node, index);
    ParseAddChild(p, node, right);
    index = node;
  }
  return index;
}

I64 ParseEq(Parser *p)
{
  I64 index;
  I64 right;
  I64 op;
  I64 node;
  index = ParseRel(p);
  while (ParseAtOp2(p, '=', '=') || ParseAtOp2(p, '!', '=')) {
    op = p->src[p->tok.start];
    ParseNext(p);
    right = ParseRel(p);
    node = ParseNew(p, ND_BINARY, op, 0, 0);
    ParseAddChild(p, node, index);
    ParseAddChild(p, node, right);
    index = node;
  }
  return index;
}

I64 ParseAnd(Parser *p)
{
  I64 index;
  I64 right;
  I64 op;
  I64 node;
  index = ParseBitOr(p);
  while (ParseAtOp2(p, '&', '&')) {
    ParseNext(p);
    right = ParseBitOr(p);
    node = ParseNew(p, ND_BINARY, '&', 0, 0);
    ParseAddChild(p, node, index);
    ParseAddChild(p, node, right);
    index = node;
  }
  return index;
}

I64 ParseOr(Parser *p)
{
  I64 index;
  I64 right;
  I64 op;
  I64 node;
  index = ParseAnd(p);
  while (ParseAtOp2(p, '|', '|')) {
    ParseNext(p);
    right = ParseAnd(p);
    node = ParseNew(p, ND_BINARY, '|', 0, 0);
    ParseAddChild(p, node, index);
    ParseAddChild(p, node, right);
    index = node;
  }
  return index;
}

I64 ParseAssign(Parser *p)
{
  I64 index;
  I64 right;
  I64 op;
  I64 node;
  index = ParseOr(p);
  if (ParseAtOp(p, '=')) {
    ParseNext(p);
    right = ParseAssign(p);
    node = ParseNew(p, ND_ASSIGN, '=', 0, 0);
    ParseAddChild(p, node, index);
    ParseAddChild(p, node, right);
    return node;
  }
  // `+=`, `-=` and the rest are assignments too, and the right side is an expression.
  if (p->tok.kind == TK_PUNCT && p->tok.len >= 2 && p->src[p->tok.start + p->tok.len - 1] == '=') {
    op = p->src[p->tok.start];
    ParseNext(p);
    right = ParseAssign(p);
    node = ParseNew(p, ND_ASSIGN, op, 0, 0);
    ParseAddChild(p, node, index);
    ParseAddChild(p, node, right);
    index = node;
  }
  return index;
}

// `cond ? a : b`. It sits above assignment in the grammar, and the middle of it is a full
// expression, so a nested ternary parses.
I64 ParseTernary(Parser *p)
{
  I64 index;
  I64 node;
  index = ParseAssign(p);
  if (ParseAtOp(p, '?')) {
    ParseNext(p);
    node = ParseNew(p, ND_BINARY, '?', 0, 0);
    ParseAddChild(p, node, index);
    ParseAddChild(p, node, ParseExpr(p));
    ParseExpectOp(p, ':', "expected : in a conditional expression");
    // The third operand is a conditional expression too, so `a ? b : c & d ? e : f` reads the
    // way C reads it: the `&` binds to `c`, and everything from there on is the false branch.
    ParseAddChild(p, node, ParseTernary(p));
    return node;
  }
  return index;
}

I64 ParseExpr(Parser *p)
{
  return ParseTernary(p);
}

// ---- statements ------------------------------------------------------------------

I64 ParseStmt(Parser *p);

I64 ParseBlock(Parser *p)
{
  I64 block;
  block = ParseNew(p, ND_BLOCK, 0, 0, 0);
  if (!ParseExpectOp(p, '{', "expected {"))
    return block;
  while (!ParseAtKind(p, TK_EOF) && !ParseAtOp(p, '}')) {
    if (ParseEatOp(p, ';'))
      continue;
    ParseAddChild(p, block, ParseStmt(p));
    if (p->errors)
      break;
  }
  ParseExpectOp(p, '}', "expected }");
  return block;
}

// A bare assembly instruction stands alone as a statement, usually without a semicolon:
// `PUSHFD` / `POPFD` around a critical section. The list is the compiler's own, because a
// name it does not know here would be read as a type and the statement after it would
// disappear.
I64 ParseIsBareInstruction(U8 *w)
{
  U8 *names[24];
  I64 i;
  names[0] = "PUSHFD";
  names[1] = "POPFD";
  names[2] = "PUSHF";
  names[3] = "POPF";
  names[4] = "CLI";
  names[5] = "STI";
  names[6] = "HLT";
  names[7] = "NOP";
  names[8] = "CLD";
  names[9] = "STD";
  names[10] = "PAUSE";
  names[11] = "CPUID";
  names[12] = "RDTSC";
  names[13] = "LFENCE";
  names[14] = "MFENCE";
  names[15] = "SFENCE";
  names[16] = "UD2";
  names[17] = "IRET";
  names[18] = "IRETD";
  names[19] = "WBINVD";
  names[20] = "INVD";
  names[21] = "SWAPGS";
  names[22] = "RDTSCP";
  names[23] = "CLTS";
  for (i = 0; i < 24; i++)
    if (StrCmp(w, names[i]) == 0)
      return 1;
  return 0;
}

// `I64 (*Pick())(I64)` is a function whose declarator starts with a parenthesis.
I64 ParseLooksLikeFuncPtrFunc(Parser *p)
{
  Lexer save_lx;
  Token save_tok;
  I64 is_func;
  if (p->tok.kind != TK_IDENT && p->tok.kind != TK_KEYWORD)
    return 0;
  save_lx = p->lx;
  save_tok = p->tok;
  ParseNext(p);
  is_func = 0;
  if (ParseAtOp(p, '(')) {
    ParseSkipParens(p);
    // The declarator's paren is followed by the signature; a body makes it a function,
    // `= mk` or `;` makes it a variable that holds a function pointer.
    if (ParseAtOp(p, '('))
      ParseSkipParens(p);
    if (ParseAtOp(p, '{'))
      is_func = 1;
  }
  p->lx = save_lx;
  p->tok = save_tok;
  return is_func;
}

// `I64 Fib(I64 n)`: a type, stars, a name and a parameter list. This has to be asked
// before the declaration test, because a declaration is the same thing without the
// parameter list.
I64 ParseLooksLikeFunction(Parser *p)
{
  Lexer save_lx;
  Token save_tok;
  I64 is_func;
  if (p->tok.kind != TK_IDENT && p->tok.kind != TK_KEYWORD)
    return 0;
  save_lx = p->lx;
  save_tok = p->tok;
  ParseNext(p);
  while (ParseAtOp(p, '*'))
    ParseNext(p);
  is_func = 0;
  if (p->tok.kind == TK_IDENT || p->tok.kind == TK_KEYWORD) {
    ParseNext(p);
    if (ParseAtOp(p, '('))
      is_func = 1;
  }
  p->lx = save_lx;
  p->tok = save_tok;
  return is_func;
}

// Skip a balanced pair of parentheses. The parser does not build the parameter list of a
// function pointer, it only has to get past it.
U0 ParseSkipParens(Parser *p)
{
  I64 depth;
  if (!ParseAtOp(p, '('))
    return;
  depth = 0;
  while (!ParseAtKind(p, TK_EOF)) {
    if (ParseAtOp(p, '('))
      depth = depth + 1;
    else if (ParseAtOp(p, ')'))
      depth = depth - 1;
    ParseNext(p);
    if (depth == 0)
      break;
  }
}

// How many names are left before this declarator ends? `I64 i` has two and the type is
// all but the last. A macro in front of the type makes three
// (`_extern CMP_TEMPLATES U32 cmp_templates[1];`), and `I64 a,b;` ends at the comma. The
// scan runs on a copy of the lexer, so nothing is consumed and nothing is decided twice.
I64 ParseNamesAhead(Parser *p)
{
  Lexer lx;
  Token t;
  I64 depth;
  I64 names;
  I64 ch;
  lx = p->lx;
  t = p->tok;
  depth = 0;
  names = 0;
  while (t.kind != TK_EOF) {
    if (depth == 0 && (t.kind == TK_IDENT || t.kind == TK_KEYWORD)) {
      // `I64 a[B*20];` has three names in it and one declarator: the names inside the
      // brackets are the dimension's, not the declaration's.
      names = names + 1;
    } else if (t.kind == TK_PUNCT && t.len == 1) {
      ch = p->src[t.start];
      if (ch == '(' || ch == '[') {
        depth = depth + 1;
      } else if (ch == ')') {
        if (depth == 0)
          break;
        depth = depth - 1;
      } else if (ch == ']') {
        depth = depth - 1;
      } else if (depth == 0 && (ch == ';' || ch == ',' || ch == '=' || ch == '{' || ch == '}')) {
        break;
      }
    }
    LexNext(&lx, &t);
  }
  return names;
}

// The type of a declaration is every name but the last, so the parser reads one name,
// then skips the rest of the type. `CDoc *doc_e` is two names and skips one; a macro in
// front of the type (`_extern CMP_TEMPLATES U32 cmp_templates[1];`) is four and skips
// three. Stars belong to the declarator and are left for it.
U0 ParseSkipTypeWords(Parser *p)
{
  I64 left;
  left = ParseNamesAhead(p);
  while (left > 1) {
    if (p->tok.kind != TK_IDENT && p->tok.kind != TK_KEYWORD)
      return;
    ParseNext(p);
    left = left - 1;
  }
}

// One declarator: stars, a name, and the suffixes that bind tighter than the stars - an
// array dimension and a parameter list. That is what makes `I64 (*fp)(I64)` a pointer to a
// function rather than a function returning I64, and the shape the compiler's parser has
// to agree with on counts.
U0 ParseDeclaratorOne(Parser *p, I64 decl)
{
  while (ParseAtOp(p, '*'))
    ParseNext(p);
  if (ParseAtOp(p, '(')) {
    ParseNext(p);
    ParseDeclaratorOne(p, decl);
    ParseExpectOp(p, ')', "expected ) in a declarator");
  } else if (p->tok.kind == TK_IDENT || p->tok.kind == TK_KEYWORD) {
    ParseAddChild(p, decl, ParseNew(p, ND_IDENT, 0, p->tok.start, p->tok.len));
    ParseNext(p);
  } else {
    ParseError(p, "expected a name in a declaration");
    return;
  }
  while (1) {
    if (ParseAtOp(p, '[')) {
      ParseNext(p);
      while (!ParseAtOp(p, ']') && !ParseAtKind(p, TK_EOF))
        ParseNext(p);
      ParseEatOp(p, ']');
      continue;
    }
    if (ParseAtOp(p, '(')) {
      ParseSkipParens(p);
      continue;
    }
    break;
  }
}

// `type [*] name [= expr] {, [*] name [= expr]}` as one declaration statement. A
// parameter list asks for the same shape without the trailing semicolon.
I64 ParseDeclIn(Parser *p, I64 need_semi)
{
  I64 decl;
  I64 init;
  I64 before;
  I64 type_start;
  I64 type_len;
  if (p->tok.kind != TK_IDENT && p->tok.kind != TK_KEYWORD) {
    ParseError(p, "expected a type");
    return ParseNew(p, ND_EMPTY, 0, 0, 0);
  }
  type_start = p->tok.start;
  type_len = p->tok.len;
  ParseNext(p);
  ParseSkipTypeWords(p);
  decl = ParseNew(p, ND_DECL, 0, type_start, type_len);
  while (1) {
    ParseDeclaratorOne(p, decl);
    if (ParseEatOp(p, '=')) {
      // `= {1,2,3}` is an initialiser list, and HolyC also writes `= 1,2,3` for an
      // array; both are read as one value so the statement ends where it should.
      if (ParseAtOp(p, '{')) {
        init = ParseNew(p, ND_EXPR, 0, 0, 0);
        ParseNext(p);
        while (!ParseAtOp(p, '}') && !ParseAtKind(p, TK_EOF)) {
          before = RVecLen(&p->nodes);
          if (ParseAtOp(p, '{')) {
            ParseNext(p);
            while (!ParseAtOp(p, '}') && !ParseAtKind(p, TK_EOF)) {
              before = RVecLen(&p->nodes);
              ParseAddChild(p, init, ParseExpr(p));
              ParseEatOp(p, ',');
              if (RVecLen(&p->nodes) == before)
                break;
            }
            ParseExpectOp(p, '}', "expected } in an initialiser");
          } else {
            ParseAddChild(p, init, ParseExpr(p));
          }
          // The comma is optional: TempleOS writes adjacent string literals in a global
          // initialiser with a line continuation and no comma between them.
          ParseEatOp(p, ',');
          if (RVecLen(&p->nodes) == before)
            break;
        }
        ParseExpectOp(p, '}', "expected } in an initialiser");
        ParseAddChild(p, decl, init);
      } else {
        init = ParseNew(p, ND_EXPR, 0, 0, 0);
        ParseAddChild(p, init, ParseExpr(p));
        // HolyC writes an array initialiser without braces too: `I64 a[3]=1,2,3;`. A
        // comma followed by a value continues the initialiser; a comma followed by a
        // name starts the next declarator.
        while (ParseAtOp(p, ',')) {
          ParseNext(p);
          if (p->tok.kind == TK_NUMBER || p->tok.kind == TK_FLOAT || p->tok.kind == TK_STRING || p->tok.kind == TK_CHAR || ParseAtOp(p, '-')) {
            ParseAddChild(p, init, ParseExpr(p));
          } else {
            ParseAddChild(p, decl, init);
            init = -1;
            break;
          }
        }
        if (init >= 0)
          ParseAddChild(p, decl, init);
        if (init < 0)
          continue;
      }
    }
    if (!ParseEatOp(p, ','))
      break;
  }
  if (need_semi)
    ParseExpectOp(p, ';', "expected ; after a declaration");
  return decl;
}

// `(A *)&b`: a user type name followed by a star is a cast, because a parenthesised
// expression does not have a star right after its first name.
I64 ParseCastLooksUserType(Parser *p)
{
  Lexer save_lx;
  Token save_tok;
  I64 is_cast;
  save_lx = p->lx;
  save_tok = p->tok;
  ParseNext(p);
  is_cast = 0;
  if (ParseAtOp(p, '*')) {
    while (ParseAtOp(p, '*'))
      ParseNext(p);
    // `(A *)x` is a cast; `(seed * 1664525)` is a product and must not be read as one.
    if (ParseAtOp(p, ')'))
      is_cast = 1;
  }
  p->lx = save_lx;
  p->tok = save_tok;
  return is_cast;
}

// One parameter: a type, stars, a name and an optional array suffix. The comma that
// separates it from the next one is left for the caller, which is why this is not
// ParseDeclIn: that one eats the comma as part of a declarator list.
I64 ParseParam(Parser *p)
{
  I64 decl;
  I64 type_start;
  I64 type_len;
  if (p->tok.kind != TK_IDENT && p->tok.kind != TK_KEYWORD) {
    ParseError(p, "expected a type");
    return ParseNew(p, ND_EMPTY, 0, 0, 0);
  }
  type_start = p->tok.start;
  type_len = p->tok.len;
  ParseNext(p);
  decl = ParseNew(p, ND_DECL, 0, type_start, type_len);
  ParseDeclaratorOne(p, decl);
  if (ParseEatOp(p, '='))
    ParseAddChild(p, decl, ParseExpr(p));
  return decl;
}

// `again:` is a label: a name and a colon. The parser reads one token at a time, so this
// looks ahead by saving the lexer and putting it back, the same way the declaration test
// does.
I64 ParseLooksLikeLabel(Parser *p)
{
  Lexer save_lx;
  Token save_tok;
  I64 is_label;
  if (p->tok.kind != TK_IDENT)
    return 0;
  save_lx = p->lx;
  save_tok = p->tok;
  ParseNext(p);
  is_label = ParseAtOp(p, ':');
  p->lx = save_lx;
  p->tok = save_tok;
  return is_label;
}

// A declaration starts with a type word followed by a name, a star or a name and a `=`.
// The parser reads one token at a time, so this looks ahead by saving the lexer and
// putting it back.
I64 ParseLooksLikeDecl(Parser *p)
{
  Lexer save_lx;
  Token save_tok;
  I64 is_decl;
  if (p->tok.kind != TK_IDENT && p->tok.kind != TK_KEYWORD)
    return 0;
  save_lx = p->lx;
  save_tok = p->tok;
  ParseNext(p);
  is_decl = 0;
  while (ParseAtOp(p, '*'))
    ParseNext(p);
  if (ParseAtOp(p, '(')) {
    // `P (*fp)() = mk;` declares a function pointer.
    ParseNext(p);
    if (ParseAtOp(p, '*'))
      is_decl = 1;
  } else if (p->tok.kind == TK_IDENT) {
    is_decl = 1;
    // `I64 Fib(...)` and `I64 *id(...)` are functions, not declarations.
    ParseNext(p);
    if (ParseAtOp(p, '('))
      is_decl = 0;
  }
  p->lx = save_lx;
  p->tok = save_tok;
  return is_decl;
}

// `class`, `union` and `enum` bodies are skipped whole: the parser does not build types,
// it only needs to get past them, and the compiler counts a class at the top of a file as
// an item rather than a statement.
U0 ParseSkipBody(Parser *p)
{
  I64 depth;
  if (!ParseEatOp(p, '{'))
    return;
  depth = 1;
  while (!ParseAtKind(p, TK_EOF) && depth > 0) {
    if (ParseAtOp(p, '{'))
      depth = depth + 1;
    else if (ParseAtOp(p, '}'))
      depth = depth - 1;
    ParseNext(p);
  }
}

I64 ParseStmtCanStartExpr(Parser *p)
{
  if (p->tok.kind == TK_IDENT || p->tok.kind == TK_KEYWORD)
    return 1;
  if (p->tok.kind == TK_STRING || p->tok.kind == TK_NUMBER || p->tok.kind == TK_FLOAT || p->tok.kind == TK_CHAR)
    return 1;
  if (ParseAtOp(p, '(') || ParseAtOp(p, '-') || ParseAtOp(p, '!') || ParseAtOp(p, '*') || ParseAtOp(p, '&') || ParseAtOp(p, '~'))
    return 1;
  return 0;
}

I64 ParseStmt(Parser *p)
{
  I64 stmt;
  if (ParseAtOp(p, '{'))
    return ParseBlock(p);
  if (p->tok.kind == TK_KEYWORD) {
    U8 word[32];
    ParseText(p, &p->tok, word, 32);
    if (StrCmp(word, "if") == 0) {
      stmt = ParseNew(p, ND_IF, 0, 0, 0);
      ParseNext(p);
      ParseExpectOp(p, '(', "expected ( after if");
      ParseAddChild(p, stmt, ParseExpr(p));
      ParseExpectOp(p, ')', "expected ) after the condition");
      ParseAddChild(p, stmt, ParseStmt(p));
      if (p->tok.kind == TK_KEYWORD) {
        ParseText(p, &p->tok, word, 32);
        if (StrCmp(word, "else") == 0) {
          ParseNext(p);
          ParseAddChild(p, stmt, ParseStmt(p));
        }
      }
      return stmt;
    }
    if (StrCmp(word, "while") == 0) {
      stmt = ParseNew(p, ND_WHILE, 0, 0, 0);
      ParseNext(p);
      ParseExpectOp(p, '(', "expected ( after while");
      ParseAddChild(p, stmt, ParseExpr(p));
      ParseExpectOp(p, ')', "expected ) after the condition");
      ParseAddChild(p, stmt, ParseStmt(p));
      return stmt;
    }
    if (StrCmp(word, "for") == 0) {
      stmt = ParseNew(p, ND_FOR, 0, 0, 0);
      ParseNext(p);
      ParseExpectOp(p, '(', "expected ( after for");
      if (ParseAtOp(p, ';')) {
        ParseAddChild(p, stmt, ParseNew(p, ND_EMPTY, 0, 0, 0));
        ParseNext(p);
      } else if (ParseLooksLikeDecl(p)) {
        ParseAddChild(p, stmt, ParseDeclIn(p, 1));
      } else {
        ParseAddChild(p, stmt, ParseExpr(p));
        while (ParseEatOp(p, ','))
          ParseAddChild(p, stmt, ParseExpr(p));
        ParseExpectOp(p, ';', "expected ; in a for");
      }
      if (ParseAtOp(p, ';')) {
        ParseAddChild(p, stmt, ParseNew(p, ND_EMPTY, 0, 0, 0));
        ParseNext(p);
      } else {
        ParseAddChild(p, stmt, ParseExpr(p));
        ParseExpectOp(p, ';', "expected ; in a for");
      }
      if (ParseAtOp(p, ')')) {
        ParseAddChild(p, stmt, ParseNew(p, ND_EMPTY, 0, 0, 0));
      } else {
        ParseAddChild(p, stmt, ParseExpr(p));
        while (ParseEatOp(p, ','))
          ParseAddChild(p, stmt, ParseExpr(p));
      }
      ParseExpectOp(p, ')', "expected ) after the for header");
      ParseAddChild(p, stmt, ParseStmt(p));
      return stmt;
    }
    if (StrCmp(word, "return") == 0) {
      stmt = ParseNew(p, ND_RETURN, 0, 0, 0);
      ParseNext(p);
      if (!ParseAtOp(p, ';'))
        ParseAddChild(p, stmt, ParseExpr(p));
      ParseExpectOp(p, ';', "expected ; after return");
      return stmt;
    }
    if (ParseIsTypeWord(word)) {
      stmt = ParseDeclIn(p, 1);
      return stmt;
    }
  }
  if (ParseLooksLikeLabel(p)) {
    stmt = ParseNew(p, ND_LABEL, 0, p->tok.start, p->tok.len);
    ParseNext(p);
    ParseExpectOp(p, ':', "expected : after a label");
    ParseAddChild(p, stmt, ParseStmt(p));
    return stmt;
  }
  if (p->tok.kind == TK_KEYWORD) {
    U8 word[32];
    ParseText(p, &p->tok, word, 32);
    if (StrCmp(word, "try") == 0) {
      stmt = ParseNew(p, ND_TRY, 0, 0, 0);
      ParseNext(p);
      ParseAddChild(p, stmt, ParseStmt(p));
      if (p->tok.kind == TK_KEYWORD) {
        ParseText(p, &p->tok, word, 32);
        if (StrCmp(word, "catch") == 0) {
          ParseNext(p);
          // `catch` may name what it catches: `catch (x)` or `catch {`.
          if (ParseAtOp(p, '(')) {
            ParseNext(p);
            while (!ParseAtOp(p, ')') && !ParseAtKind(p, TK_EOF))
              ParseNext(p);
            ParseEatOp(p, ')');
          }
          ParseAddChild(p, stmt, ParseStmt(p));
        }
      }
      return stmt;
    }
    if (StrCmp(word, "switch") == 0) {
      stmt = ParseNew(p, ND_SWITCH, 0, 0, 0);
      ParseNext(p);
      // HolyC writes `switch (x)` and also `switch [x]`.
      if (ParseAtOp(p, '[')) {
        ParseNext(p);
        ParseAddChild(p, stmt, ParseExpr(p));
        ParseExpectOp(p, ']', "expected ] after the switch value");
      } else {
        ParseExpectOp(p, '(', "expected ( after switch");
        ParseAddChild(p, stmt, ParseExpr(p));
        ParseExpectOp(p, ')', "expected ) after the switch value");
      }
      ParseAddChild(p, stmt, ParseStmt(p));
      return stmt;
    }
    if (StrCmp(word, "do") == 0) {
      stmt = ParseNew(p, ND_DOWHILE, 0, 0, 0);
      ParseNext(p);
      ParseAddChild(p, stmt, ParseStmt(p));
      if (p->tok.kind == TK_KEYWORD) {
        ParseText(p, &p->tok, word, 32);
        if (StrCmp(word, "while") == 0) {
          ParseNext(p);
          ParseExpectOp(p, '(', "expected ( after do/while");
          ParseAddChild(p, stmt, ParseExpr(p));
          ParseExpectOp(p, ')', "expected ) after the do/while condition");
          ParseEatOp(p, ';');
        }
      }
      return stmt;
    }
    if (StrCmp(word, "case") == 0) {
      stmt = ParseNew(p, ND_CASE, 0, 0, 0);
      ParseNext(p);
      // `case:` with no value is not `default`: HolyC takes one more than the case
      // before it. The tree keeps it as a case with no value.
      if (!ParseAtOp(p, ':'))
        ParseAddChild(p, stmt, ParseExpr(p));
      // `case 1...5:` is a range, written as `..` and `.` by the lexer.
      if (ParseAtOp2(p, '.', '.')) {
        ParseNext(p);
        ParseEatOp(p, '.');
        ParseAddChild(p, stmt, ParseExpr(p));
      }
      ParseExpectOp(p, ':', "expected : after a case");
      return stmt;
    }
    if (StrCmp(word, "default") == 0) {
      stmt = ParseNew(p, ND_CASE, 0, 0, 0);
      ParseNext(p);
      ParseExpectOp(p, ':', "expected : after default");
      return stmt;
    }
    if (StrCmp(word, "break") == 0) {
      stmt = ParseNew(p, ND_BREAK, 0, 0, 0);
      ParseNext(p);
      ParseEatOp(p, ';');
      return stmt;
    }
    if (StrCmp(word, "continue") == 0) {
      stmt = ParseNew(p, ND_CONTINUE, 0, 0, 0);
      ParseNext(p);
      ParseEatOp(p, ';');
      return stmt;
    }
    if (StrCmp(word, "goto") == 0) {
      stmt = ParseNew(p, ND_GOTO, 0, 0, 0);
      ParseNext(p);
      if (p->tok.kind == TK_IDENT)
        ParseNext(p);
      ParseEatOp(p, ';');
      return stmt;
    }
    if (StrCmp(word, "class") == 0 || StrCmp(word, "union") == 0 || StrCmp(word, "enum") == 0) {
      stmt = ParseNew(p, ND_DECL, 0, p->tok.start, p->tok.len);
      ParseNext(p);
      while (!ParseAtOp(p, '{') && !ParseAtOp(p, ';') && !ParseAtKind(p, TK_EOF))
        ParseNext(p);
      ParseSkipBody(p);
      ParseEatOp(p, ';');
      return stmt;
    }
  }
  if (p->tok.kind == TK_IDENT) {
    U8 ins[24];
    ParseText(p, &p->tok, ins, 24);
    if (ParseIsBareInstruction(ins)) {
      stmt = ParseNew(p, ND_EXPR, 0, 0, 0);
      ParseNext(p);
      ParseEatOp(p, ';');
      return stmt;
    }
  }
  if (ParseLooksLikeDecl(p)) {
    stmt = ParseDeclIn(p, 1);
    return stmt;
  }
  if (ParseStmtCanStartExpr(p)) {
    // `Foo(bar);` is an expression statement; `Foo bar;` was a declaration and was
    // answered above by the lookahead.
    stmt = ParseNew(p, ND_EXPR, 0, 0, 0);
    ParseAddChild(p, stmt, ParseExpr(p));
    while (ParseEatOp(p, ','))
      ParseAddChild(p, stmt, ParseExpr(p));
    ParseExpectOp(p, ';', "expected ; after an expression");
    return stmt;
  }
  if (ParseEatOp(p, ';'))
    return ParseNew(p, ND_EMPTY, 0, 0, 0);
  ParseError(p, "expected a statement");
  ParseNext(p);
  return ParseNew(p, ND_EMPTY, 0, 0, 0);
}

// ---- top level -------------------------------------------------------------------

// `type name(params) { ... }`, the only item this parser builds. A global declaration is
// read as a declaration statement, which is what the compiler's counter does with it too.
I64 ParseFunction(Parser *p)
{
  I64 func;
  I64 type_start;
  I64 type_len;
  U8 word[64];
  type_start = p->tok.start;
  type_len = p->tok.len;
  ParseNext(p);
  if (ParseAtOp(p, '*'))
    ParseNext(p);
  func = ParseNew(p, ND_FUNC, 0, type_start, type_len);
  if (ParseAtOp(p, '(')) {
    // `I64 (*Pick())(I64)`: a function that returns a function pointer. The declarator is
    // read for its name and then the item ends at the semicolon.
    ParseSkipParens(p);
    if (ParseAtOp(p, '('))
      ParseSkipParens(p);
    if (ParseAtOp(p, '{'))
      ParseAddChild(p, func, ParseBlock(p));
    else
      ParseEatOp(p, ';');
    return func;
  }
  if (p->tok.kind != TK_IDENT && p->tok.kind != TK_KEYWORD) {
    ParseError(p, "expected a function name");
    return func;
  }
  ParseAddChild(p, func, ParseNew(p, ND_IDENT, 0, p->tok.start, p->tok.len));
  ParseNext(p);
  if (ParseExpectOp(p, '(', "expected ( after the function name")) {
    while (!ParseAtOp(p, ')') && !ParseAtKind(p, TK_EOF)) {
      if (ParseAtOp2(p, '.', '.')) {
        ParseNext(p);
        ParseEatOp(p, '.');
        ParseEatOp(p, ',');
        continue;
      }
      ParseAddChild(p, func, ParseParam(p));
      if (!ParseEatOp(p, ','))
        break;
    }
    ParseExpectOp(p, ')', "expected ) after the parameters");
  }
  if (ParseAtOp(p, '{'))
    ParseAddChild(p, func, ParseBlock(p));
  else
    ParseExpectOp(p, ';', "expected a body");
  return func;
}

I64 ParseProgram(Parser *p)
{
  I64 program;
  I64 line;
  program = ParseNew(p, ND_PROGRAM, 0, 0, 0);
  while (!ParseAtKind(p, TK_EOF) && p->errors == 0) {
    if (ParseEatOp(p, ';'))
      continue;
    // `public`, `extern`, `import` and `static` sit in front of a declaration or a
    // function and say nothing this parser needs.
    if (p->tok.kind == TK_KEYWORD) {
      U8 mod[24];
      ParseText(p, &p->tok, mod, 24);
      // `import U8 *Doc2PlainText(CDoc *doc);` says where a function comes from, the
      // way `#include` does, so the compiler keeps it as a directive and not as a
      // function. Skipping to the semicolon counts it the same way.
      if (StrCmp(mod, "import") == 0) {
        while (!ParseAtOp(p, ';') && !ParseAtKind(p, TK_EOF))
          ParseNext(p);
        ParseEatOp(p, ';');
        continue;
      }
      if (StrCmp(mod, "public") == 0 || StrCmp(mod, "extern") == 0 || StrCmp(mod, "static") == 0 || StrCmp(mod, "_extern") == 0 || StrCmp(mod, "_public") == 0 || StrCmp(mod, "_intern") == 0) {
        ParseNext(p);
        continue;
      }
    }
    // A `#include` or `#define` line is not part of the language the parser builds a
    // tree for; it is skipped by line, which the token carries.
    if (ParseAtOp(p, '#')) {
      line = p->tok.line;
      while (!ParseAtKind(p, TK_EOF) && p->tok.line == line)
        ParseNext(p);
      // A directive can carry a string over several lines with a backslash, and the
      // lexer joins those lines, so the continuation is a string token on the next line.
      while (p->tok.kind == TK_STRING && p->tok.line == line + 1) {
        line = p->tok.line;
        ParseNext(p);
      }
      continue;
    }
    if (p->tok.kind == TK_KEYWORD) {
      U8 word[32];
      ParseText(p, &p->tok, word, 32);
      if (StrCmp(word, "typedef") == 0) {
      line = p->tok.line;
      while (!ParseAtKind(p, TK_EOF) && p->tok.line == line)
        ParseNext(p);
      continue;
    }
    if (StrCmp(word, "class") == 0 || StrCmp(word, "union") == 0 || StrCmp(word, "enum") == 0) {
        ParseNext(p);
        while (!ParseAtOp(p, '{') && !ParseAtOp(p, ';') && !ParseAtKind(p, TK_EOF))
          ParseNext(p);
        ParseSkipBody(p);
        ParseEatOp(p, ';');
        continue;
      }
    }
    if (ParseLooksLikeFuncPtrFunc(p))
      ParseAddChild(p, program, ParseFunction(p));
    else if (ParseLooksLikeFunction(p))
      ParseAddChild(p, program, ParseFunction(p));
    else if (ParseLooksLikeDecl(p))
      ParseAddChild(p, program, ParseDeclIn(p, 1));
    else if (ParseStmtCanStartExpr(p))
      // TempleOS runs a statement written at the top of a file when the file loads, and
      // the compiler's counter counts it as a statement.
      ParseAddChild(p, program, ParseStmt(p));
    else if (p->tok.kind == TK_IDENT || p->tok.kind == TK_KEYWORD)
      ParseAddChild(p, program, ParseFunction(p));
    else {
      ParseError(p, "expected a function");
      break;
    }
  }
  return program;
}

I64 ParseCountDeclarators(Parser *p, I64 index)
{
  ParseNode *n;
  I64 count;
  I64 child;
  n = (ParseNode *)RVecGet(&p->nodes, index);
  count = 0;
  child = n->child;
  while (child >= 0) {
    if (((ParseNode *)RVecGet(&p->nodes, child))->kind == ND_IDENT)
      count = count + 1;
    child = ((ParseNode *)RVecGet(&p->nodes, child))->next;
  }
  return count;
}

// Statements, counted the way the compiler's own counter counts them: a block is one
// statement plus the statements inside it, an if is one plus its arms, and so on.
I64 ParseCountStmts(Parser *p, I64 index)
{
  ParseNode *n;
  I64 count;
  I64 child;
  I64 names;
  n = (ParseNode *)RVecGet(&p->nodes, index);
  if (n->kind == ND_FOR) {
    // The init, condition and step are not statements in the compiler's count; only the
    // body is. The body is the last child.
    count = 1;
    child = n->child;
    while (child >= 0) {
      if (((ParseNode *)RVecGet(&p->nodes, child))->next < 0)
        count = count + ParseCountStmts(p, child);
      child = ((ParseNode *)RVecGet(&p->nodes, child))->next;
    }
    return count;
  }
  if (n->kind == ND_TRY) {
    // The compiler reads `try <block>` as the block itself and drops what follows
    // `catch` after parsing it, so a handler is not in its tree and not in its count.
    // The handler stays in this tree; only the count follows the compiler.
    if (n->child < 0)
      return 0;
    return ParseCountStmts(p, n->child);
  }
  if (n->kind == ND_BLOCK || n->kind == ND_IF || n->kind == ND_WHILE) {
    count = 1;
    child = n->child;
    while (child >= 0) {
      count = count + ParseCountStmts(p, child);
      child = ((ParseNode *)RVecGet(&p->nodes, child))->next;
    }
    return count;
  }
  if (n->kind == ND_DECL) {
    // The compiler folds every declarator after the first into a declaration of its own
    // inside a nested block, so `I64 a, b, c;` is five statements there: three
    // declarations and two blocks. This counts the same shape, and counts declarators
    // rather than children: the initialiser is a child too.
    names = ParseCountDeclarators(p, index);
    if (names < 1)
      return 1;
    return 1 + 2 * (names - 1);
  }
  if (n->kind == ND_SWITCH || n->kind == ND_DOWHILE || n->kind == ND_LABEL) {
    // The statement itself, plus its body: the switch value is not a statement.
    count = 1;
    child = n->child;
    if (n->kind == ND_SWITCH)
      child = ((ParseNode *)RVecGet(&p->nodes, child))->next;
    if (child >= 0)
      count = count + ParseCountStmts(p, child);
    return count;
  }
  if (n->kind == ND_RETURN || n->kind == ND_EXPR || n->kind == ND_EMPTY)
    return 1;
  if (n->kind == ND_CASE || n->kind == ND_BREAK || n->kind == ND_CONTINUE || n->kind == ND_GOTO)
    return 1;
  return 0;
}

I64 ParseCountFuncs(Parser *p, I64 index)
{
  ParseNode *n;
  I64 count;
  I64 child;
  n = (ParseNode *)RVecGet(&p->nodes, index);
  count = 0;
  child = n->child;
  while (child >= 0) {
    if (((ParseNode *)RVecGet(&p->nodes, child))->kind == ND_FUNC)
      count = count + 1;
    child = ((ParseNode *)RVecGet(&p->nodes, child))->next;
  }
  return count;
}

// The function count and the statement count of a whole file, in the shape
// `holycpp parse` prints them, so the two can be compared.
I64 ParseCount(Parser *p, I64 *funcs, I64 *stmts)
{
  ParseNode *n;
  I64 child;
  I64 inner;
  *funcs = 0;
  *stmts = 0;
  n = (ParseNode *)RVecGet(&p->nodes, 0);
  child = n->child;
  while (child >= 0) {
    if (((ParseNode *)RVecGet(&p->nodes, child))->kind != ND_FUNC && ((ParseNode *)RVecGet(&p->nodes, child))->kind != ND_DECL)
      *stmts = *stmts + ParseCountStmts(p, child);
    if (((ParseNode *)RVecGet(&p->nodes, child))->kind == ND_FUNC) {
      *funcs = *funcs + 1;
      inner = ((ParseNode *)RVecGet(&p->nodes, child))->child;
      while (inner >= 0) {
        if (((ParseNode *)RVecGet(&p->nodes, inner))->kind == ND_BLOCK)
          *stmts = *stmts + ParseCountStmts(p, inner);
        inner = ((ParseNode *)RVecGet(&p->nodes, inner))->next;
      }
    }
    child = ((ParseNode *)RVecGet(&p->nodes, child))->next;
  }
  return 1;
}

// A node and its subtree, printed with two spaces per level, for a test to compare.
U0 ParseDump(Parser *p, I64 index, I64 depth, U8 *buf, I64 cap)
{
  ParseNode *n;
  I64 child;
  I64 i;
  n = (ParseNode *)RVecGet(&p->nodes, index);
  for (i = 0; i < depth; i++)
    "%s", "  ";
  if (n->kind == ND_IDENT || n->kind == ND_STRING) {
    Token t;
    t.kind = n->kind;
    t.line = 0;
    t.start = n->a;
    t.len = n->b;
    t.value = 0;
    LexLexeme(buf, cap, p->src, &t);
    "%s %s\n", NodeKindName(n->kind), buf;
  } else if (n->kind == ND_NUMBER || n->kind == ND_CHAR) {
    "%s %d\n", NodeKindName(n->kind), n->a;
  } else if (n->kind == ND_BINARY || n->kind == ND_UNARY || n->kind == ND_ASSIGN) {
    "%s %d\n", NodeKindName(n->kind), n->op;
  } else {
    "%s\n", NodeKindName(n->kind);
  }
  child = n->child;
  while (child >= 0) {
    ParseDump(p, child, depth + 1, buf, cap);
    child = ((ParseNode *)RVecGet(&p->nodes, child))->next;
  }
}

#endif
