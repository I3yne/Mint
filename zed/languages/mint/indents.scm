; Blocks that close with a word.
; @start: the block begins after the word, not at an annotation on the line
; above it.
(method_declaration
  "func" @start
  "end" @end) @indent

(handler_declaration
  "on" @start
  "end" @end) @indent

(enum_declaration
  "end" @end) @indent

(struct_declaration
  "end" @end) @indent

(interface_declaration
  "end" @end) @indent

(if_statement
  "end" @end) @indent

(for_statement
  "end" @end) @indent

(while_statement
  "end" @end) @indent

(do_statement
  "end" @end) @indent

(repeat_statement
  "until" @end) @indent

(function_definition
  "end" @end) @indent

(function_declaration
  "end" @end) @indent

(local_function_declaration
  "end" @end) @indent

; `case` and `else` stand at the level of their `match`; only their bodies
; are indented, so the match itself is not an indent block.
(case_clause) @indent

(match_else_clause) @indent

; Brackets.
(_
  "{"
  "}" @end) @indent

(_
  "["
  "]" @end) @indent

(_
  "("
  ")" @end) @indent
