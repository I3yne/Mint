; The outline of a .mint file: the class line, then every member in file
; order. Annotations and modifiers are part of the label, so a replicated
; field reads `@replicated var hp`.

(class_name_directive
  [
    "className"
    "name"
  ] @context
  name: (identifier) @name) @item

(field_declaration
  (annotation
    "@" @context
    name: (identifier) @context)*
  [
    "private"
    "static"
    "reactive"
    "override"
  ]* @context
  "var" @context
  name: (identifier) @name) @item

(owned_field_declaration
  (annotation
    "@" @context
    name: (identifier) @context)*
  "has" @context
  name: (identifier) @name) @item

(requirement_declaration
  "requires" @context
  [
    "var"
    "func"
  ] @context
  name: (identifier) @name) @item

(signal_declaration
  (annotation
    "@" @context
    name: (identifier) @context)*
  "signal" @context
  name: (identifier) @name) @item

(method_declaration
  (annotation
    "@" @context
    name: (identifier) @context)*
  [
    "private"
    "static"
    "reactive"
    "override"
  ]* @context
  "func" @context
  name: (identifier) @name) @item

(method_signature
  "func" @context
  name: (identifier) @name) @item

(handler_declaration
  (annotation
    "@" @context
    name: (identifier) @context)*
  "on" @context
  event: (_) @name) @item

(enum_declaration
  "enum" @context
  name: (identifier) @name) @item

(enum_member
  name: (identifier) @name) @item

(struct_declaration
  "struct" @context
  name: (identifier) @name) @item

(struct_field
  name: (identifier) @name) @item

(interface_declaration
  "interface" @context
  name: (identifier) @name) @item

; Luau at the top of a file.
(source_file
  (variable_declaration
    "local" @context
    (binding
      name: (identifier) @name)) @item)

(source_file
  (local_function_declaration
    "local" @context
    "function" @context
    name: (identifier) @name) @item)

(source_file
  (type_definition
    "export"? @context
    "type" @context
    "function"? @context
    name: (identifier) @name) @item)
