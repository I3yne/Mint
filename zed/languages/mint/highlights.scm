; Highlighting for Mint in Zed.
;
; Order matters. Where two captures start at the same place, Zed paints with
; the one whose pattern is later in this file, so the general patterns come
; first and each later section refines the ones before it.
; Capture names are the ones Zed documents; scripts/zed_check.py rejects others.

; ---- Names ----------------------------------------------------------------

(identifier) @variable

((identifier) @constant
  (#match? @constant "^[A-Z][A-Z0-9_]+$"))

((identifier) @variable.special
  (#any-of? @variable.special "self" "super"))

(parameter
  name: (identifier) @variable.parameter)

(named_type
  name: (identifier) @variable.parameter)

; Members, table keys and record fields.
(dot_index_expression
  field: (identifier) @property)

(field
  name: (identifier) @property)

(table_property
  name: (identifier) @property)

(struct_field
  name: (identifier) @property)

(field_declaration
  name: (identifier) @property)

(owned_field_declaration
  name: (identifier) @property)

(owned_field_declaration
  method: (identifier) @function)

(requirement_declaration
  "var"
  name: (identifier) @property)

; ---- Functions -------------------------------------------------------------

(function_call
  name: (variable
    (identifier) @function))

(function_call
  name: (variable
    (dot_index_expression
      field: (identifier) @function)))

(function_call
  name: (method_index_expression
    method: (identifier) @function))

; Enemy.new(...): the class and its constructor.
(function_call
  name: (variable
    (dot_index_expression
      table: (variable
        (identifier) @type)
      field: (identifier) @constructor))
  (#eq? @constructor "new"))

(method_declaration
  name: (identifier) @function)

(method_signature
  name: (identifier) @function)

(requirement_declaration
  "func"
  name: (identifier) @function)

(signal_declaration
  name: (identifier) @function)

(local_function_declaration
  name: (identifier) @function)

(function_declaration
  name: (identifier) @function)

(type_definition
  "function"
  name: (identifier) @function)

; on Heartbeat(dt) / on Players.PlayerAdded(player): the event is the name.
(handler_declaration
  event: (identifier) @function)

(event_member
  name: (identifier) @property)

(handler_declaration
  event: (event_member
    name: (identifier) @function))

; ---- Types -----------------------------------------------------------------

(type_reference
  name: (identifier) @type)

((type_reference
  name: (identifier) @type.builtin)
  (#any-of? @type.builtin
    "any" "boolean" "buffer" "never" "number" "string" "thread" "unknown" "vector"))

(type_definition
  "type"
  name: (identifier) @type)

(generic_parameter
  name: (identifier) @type)

(generic_type_pack
  (identifier) @type)

(access_modifier) @keyword

(class_name_directive
  name: (identifier) @type)

(extends_directive
  parent: (identifier) @type)

(implements_directive
  interface: (identifier) @type)

(use_directive
  component: (identifier) @type)

(service_directive
  service: (identifier) @type)

(package_directive
  package: (identifier) @type)

(tags_directive
  tag: (identifier) @label)

(order_clause
  class: (identifier) @type)

(is_expression
  class: (identifier) @type)

(struct_declaration
  name: (identifier) @type)

(interface_declaration
  name: (identifier) @type)

(enum_declaration
  name: (identifier) @enum)

(enum_member
  name: (identifier) @variant)

; ---- Literals --------------------------------------------------------------

(number) @number

[
  (true)
  (false)
] @boolean

(nil) @constant.builtin

(string) @string

(escape_sequence) @string.escape

; The expression inside `...{here}...` is code again, not string.
(interpolation) @embedded

(comment) @comment

((comment) @comment.doc
  (#match? @comment.doc "^---"))

; --!strict, --!native, --!nolint ...
((comment) @preproc
  (#match? @preproc "^--!"))

; ---- Operators and punctuation ---------------------------------------------

[
  "+"
  "-"
  "*"
  "/"
  "//"
  "%"
  "^"
  "#"
  ".."
  "=="
  "~="
  "<"
  "<="
  ">"
  ">="
  "="
  ":="
  "+="
  "-="
  "*="
  "/="
  "//="
  "%="
  "^="
  "..="
  "::"
  "->"
  "|"
  "&"
  "?"
  "..."
] @operator

[
  "."
  ","
  ";"
  ":"
] @punctuation.delimiter

[
  "("
  ")"
  "["
  "]"
  "{"
  "}"
] @punctuation.bracket

(type_arguments
  "<" @punctuation.bracket
  ">" @punctuation.bracket)

(generic_parameters
  "<" @punctuation.bracket
  ">" @punctuation.bracket)

; These two refine tokens the lists above already caught, so they come after.
(interpolation
  "{" @punctuation.special
  "}" @punctuation.special)

(vararg_expression) @variable.special

; ---- Keywords --------------------------------------------------------------

; Luau.
[
  "and"
  "do"
  "else"
  "elseif"
  "end"
  "export"
  "for"
  "function"
  "if"
  "in"
  "local"
  "not"
  "or"
  "repeat"
  "return"
  "then"
  "type"
  "typeof"
  "until"
  "while"
  (break_statement)
  (continue_statement)
] @keyword

; Mint. These words are keywords only where the grammar reads them as such;
; `local on = 1` and `string.match` stay ordinary names.
[
  "className"
  "name"
  "extends"
  "implements"
  "service"
  "package"
  "tags"
  "dynamic"
  "tracked"
  "pooled"
  "use"
  "var"
  "func"
  "private"
  "static"
  "override"
  "reactive"
  "signal"
  "on"
  "enum"
  "struct"
  "interface"
  "has"
  "delegates"
  "requires"
  "before"
  "after"
  "priority"
  "match"
  "case"
  "is"
] @keyword

; replicate(field) is written like a call and read by the compiler as a statement.
((function_call
  name: (variable
    (identifier) @keyword))
  (#eq? @keyword "replicate"))

; ---- Annotations -----------------------------------------------------------

(annotation
  "@" @attribute
  name: (identifier) @attribute)
