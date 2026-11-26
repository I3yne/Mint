("(" @open
  ")" @close)

("[" @open
  "]" @close)

("{" @open
  "}" @close)

(type_arguments
  "<" @open
  ">" @close)

(generic_parameters
  "<" @open
  ">" @close)

(("\"" @open
  "\"" @close)
  (#set! rainbow.exclude))

(("'" @open
  "'" @close)
  (#set! rainbow.exclude))

(("`" @open
  "`" @close)
  (#set! rainbow.exclude))

; Block words and their `end`, so the matching word is shown with the cursor
; on either of them.
((method_declaration
  "func" @open
  "end" @close)
  (#set! rainbow.exclude))

((handler_declaration
  "on" @open
  "end" @close)
  (#set! rainbow.exclude))

((enum_declaration
  "enum" @open
  "end" @close)
  (#set! rainbow.exclude))

((struct_declaration
  "struct" @open
  "end" @close)
  (#set! rainbow.exclude))

((interface_declaration
  "interface" @open
  "end" @close)
  (#set! rainbow.exclude))

((match_statement
  "match" @open
  "end" @close)
  (#set! rainbow.exclude))

((if_statement
  "if" @open
  "end" @close)
  (#set! rainbow.exclude))

((for_statement
  "for" @open
  "end" @close)
  (#set! rainbow.exclude))

((while_statement
  "while" @open
  "end" @close)
  (#set! rainbow.exclude))

((do_statement
  "do" @open
  "end" @close)
  (#set! rainbow.exclude))

((repeat_statement
  "repeat" @open
  "until" @close)
  (#set! rainbow.exclude))

((function_definition
  "function" @open
  "end" @close)
  (#set! rainbow.exclude))

((function_declaration
  "function" @open
  "end" @close)
  (#set! rainbow.exclude))

((local_function_declaration
  "function" @open
  "end" @close)
  (#set! rainbow.exclude))
