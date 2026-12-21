/**
 * @file Tree-sitter grammar for Mint: Luau plus class declarations.
 * @license MIT
 *
 * The Lua and Luau statement, expression, number and name rules follow
 * tree-sitter-lua (c) 2021 Munif Tanjim and tree-sitter-luau (c) 2023 Amaan
 * Qureshi, both MIT; their node names are kept where the construct is the
 * same. The type grammar, the strings, the scanner and every Mint rule are
 * written for this repository. See LICENSE and docs/DECISIONS.md D141.
 *
 * Mint's own parser (crates/mint-core/src/{parser,skeleton,data_file,
 * interface_file}.rs and body/prepass.rs) works line by line and treats its
 * keywords as contextual. This grammar is token based: a Mint keyword is a
 * keyword only where a declaration may start, so `local on = 1` and
 * `string.match` stay ordinary Luau.
 */

/// <reference types="tree-sitter-cli/dsl" />
// @ts-check

const PREC = {
  OR: 1, // or
  AND: 2, // and
  COMPARE: 3, // < > <= >= ~= ==
  CONCAT: 8, // ..
  PLUS: 9, // + -
  MULTI: 10, // * / // %
  UNARY: 12, // not # -
  POWER: 13, // ^
  CAST: 14, // ::
  IS: 15, // is
};

const TYPE_PREC = {
  FUNCTION: 0, // ->
  UNION: 1, // |
  INTERSECTION: 2, // &
  OPTIONAL: 3, // ?
};

const sep1 = (rule, separator) => seq(rule, repeat(seq(separator, rule)));
const commaSep1 = (rule) => sep1(rule, ',');
const commaSep = (rule) => optional(commaSep1(rule));
// One or more names, a trailing comma allowed; the compiler accepts it in
// both the one-name form (`service Players,`) and inside braces.
const commaSepTrailing = (rule) => seq(commaSep1(rule), optional(','));

module.exports = grammar({
  name: 'mint',

  extras: ($) => [$.comment, /\s/],

  externals: ($) => [
    $._long_comment,
    $._long_string,
    $._double_quote_content,
    $._single_quote_content,
    $._interpolated_content,
    $._member_name,
    $._error_sentinel,
  ],

  supertypes: ($) => [$.statement, $.expression, $.type],

  word: ($) => $.identifier,

  conflicts: ($) => [
    // `on Source().Changed(value)`: which parenthesis pair is the handler's
    // parameter list is known only after the closing parenthesis.
    [$.arguments, $.parameters],
    [$.variable, $.parameter],
    [$.expression, $.parameter],
  ],

  rules: {
    source_file: ($) => repeat($._item),

    _item: ($) =>
      choice(
        $._file_annotations,
        $.class_name_directive,
        $.extends_directive,
        $.implements_directive,
        $.service_directive,
        $.package_directive,
        $.tags_directive,
        $.pooled_directive,
        $.use_directive,
        $.field_declaration,
        $.owned_field_declaration,
        $.requirement_declaration,
        $.signal_declaration,
        $.method_declaration,
        $.handler_declaration,
        $.enum_declaration,
        $.struct_declaration,
        $.interface_declaration,
        $.variable_declaration,
        $.local_function_declaration,
        $.type_definition,
      ),

    // ---- Mint: annotations and header lines -------------------------------

    // @server, @ready, @remote(timeout = 5), @bind(Enemy)
    annotation: ($) =>
      seq(
        '@',
        field('name', $.identifier),
        optional(field('arguments', $.annotation_arguments)),
      ),
    annotation_arguments: ($) => seq('(', optional($._field_list), ')'),

    // One or more annotations in a row. Before a member (`var`, `func`, `on`,
    // `signal`, `has`, `requires`) they belong to that member's node; anywhere
    // else (`@server` before `className`, or with nothing after them yet) they
    // stand on their own in the file.
    _annotations: ($) => prec.right(repeat1($.annotation)),
    _file_annotations: ($) => prec(-1, $._annotations),

    class_name_directive: ($) =>
      seq(choice('className', 'name'), field('name', $.identifier)),
    extends_directive: ($) =>
      seq('extends', field('parent', choice($.identifier, $.string))),
    implements_directive: ($) =>
      seq('implements', commaSep1(field('interface', $.identifier))),
    // A name list in a declaration header: either comma-separated on the
    // line, or a brace block (names separated by commas, one per line is the
    // documented style, a trailing comma allowed, blank lines and comments
    // allowed inside, an empty block declares nothing).
    service_directive: ($) =>
      seq(
        'service',
        choice(
          commaSepTrailing(field('service', $.identifier)),
          seq('{', optional(commaSepTrailing(field('service', $.identifier))), '}'),
        ),
      ),
    package_directive: ($) =>
      seq(
        'package',
        choice(
          commaSepTrailing(field('package', $.identifier)),
          seq('{', optional(commaSepTrailing(field('package', $.identifier))), '}'),
        ),
      ),
    tags_directive: ($) =>
      seq(
        optional(choice('dynamic', 'tracked')),
        'tags',
        commaSep(field('tag', $.identifier)),
      ),
    pooled_directive: ($) => seq('pooled', optional(field('capacity', $.number))),
    use_directive: ($) =>
      seq('use', commaSep1(field('component', choice($.identifier, $.string)))),

    // ---- Mint: members ----------------------------------------------------

    _modifier: (_) => choice('private', 'static', 'reactive', 'override'),

    // var Health: number = 100 | var Speed := 12 | private static var Count = 0
    field_declaration: ($) =>
      seq(
        optional($._annotations),
        repeat($._modifier),
        'var',
        optional(field('name', alias($._member_name, $.identifier))),
        optional(
          choice(
            seq(
              ':',
              field('type', $.type),
              optional(seq('=', optional(field('value', $.expression)))),
            ),
            seq(choice(':=', '='), optional(field('value', $.expression))),
          ),
        ),
      ),

    // has inventory := Inventory.new() delegates Add, Remove
    owned_field_declaration: ($) =>
      seq(
        optional($._annotations),
        'has',
        field('name', alias($._member_name, $.identifier)),
        ':=',
        field('value', $.expression),
        optional(seq('delegates', commaSep1(field('method', $.identifier)))),
      ),

    // requires var hp: number | requires func Die()
    requirement_declaration: ($) =>
      seq(
        optional($._annotations),
        'requires',
        choice(
          seq('var', field('name', alias($._member_name, $.identifier)), ':', field('type', $.type)),
          $._method_signature,
        ),
      ),

    signal_declaration: ($) =>
      seq(
        optional($._annotations),
        'signal',
        field('name', alias($._member_name, $.identifier)),
        field('parameters', $.parameters),
      ),

    _method_signature: ($) =>
      seq(
        'func',
        field('name', alias($._member_name, $.identifier)),
        field('parameters', $.parameters),
        optional(seq(':', field('returns', $._return_type))),
      ),

    // func Damage(amount: number) ... end
    method_declaration: ($) =>
      seq(
        optional($._annotations),
        repeat($._modifier),
        $._method_signature,
        optional(field('body', $.block)),
        'end',
      ),

    // An interface lists signatures; nothing in it has a body.
    method_signature: ($) => $._method_signature,

    // on Heartbeat(dt) after Other priority 2 ... end
    handler_declaration: ($) =>
      seq(
        optional($._annotations),
        'on',
        field('event', $._event),
        field('parameters', $.parameters),
        repeat($.order_clause),
        optional(field('body', $.block)),
        'end',
      ),
    _event: ($) => choice(alias($._member_name, $.identifier), $.event_member, $.event_call),
    event_member: ($) =>
      seq(field('source', $._event), '.', field('name', $.identifier)),
    event_call: ($) =>
      seq(field('source', $._event), field('arguments', $.arguments)),
    order_clause: ($) =>
      choice(
        seq(choice('before', 'after'), commaSep1(field('class', $.identifier))),
        seq('priority', optional('-'), field('value', $.number)),
      ),

    enum_declaration: ($) =>
      seq('enum', field('name', alias($._member_name, $.identifier)), repeat($.enum_member), 'end'),
    enum_member: ($) => field('name', $.identifier),

    struct_declaration: ($) =>
      seq('struct', field('name', alias($._member_name, $.identifier)), repeat($.struct_field), 'end'),
    struct_field: ($) =>
      seq(
        field('name', $.identifier),
        ':',
        field('type', $.type),
        optional(seq('=', field('value', $.expression))),
      ),

    interface_declaration: ($) =>
      seq(
        'interface',
        field('name', alias($._member_name, $.identifier)),
        repeat(choice($.method_signature, $.signal_declaration)),
        'end',
      ),

    // ---- Luau statements --------------------------------------------------

    block: ($) =>
      choice(
        seq(repeat1($.statement), optional($.return_statement)),
        $.return_statement,
      ),

    statement: ($) =>
      choice(
        $.empty_statement,
        $.assignment_statement,
        $.update_statement,
        $.function_call,
        $.break_statement,
        $.continue_statement,
        $.do_statement,
        $.while_statement,
        $.repeat_statement,
        $.if_statement,
        $.for_statement,
        $.function_declaration,
        $.local_function_declaration,
        $.variable_declaration,
        $.type_definition,
        $.match_statement,
      ),

    return_statement: ($) =>
      seq('return', optional($.expression_list), optional(';')),

    empty_statement: (_) => ';',

    assignment_statement: ($) =>
      seq($.variable_list, '=', $.expression_list),
    variable_list: ($) => commaSep1($.variable),
    expression_list: ($) => commaSep1($.expression),

    update_statement: ($) =>
      seq(
        field('target', $.variable),
        field(
          'operator',
          choice('+=', '-=', '*=', '/=', '//=', '%=', '^=', '..='),
        ),
        field('value', $.expression),
      ),

    break_statement: (_) => 'break',
    continue_statement: (_) => 'continue',

    do_statement: ($) => seq('do', optional(field('body', $.block)), 'end'),

    while_statement: ($) =>
      seq(
        'while',
        field('condition', $.expression),
        'do',
        optional(field('body', $.block)),
        'end',
      ),

    repeat_statement: ($) =>
      seq(
        'repeat',
        optional(field('body', $.block)),
        'until',
        field('condition', $.expression),
      ),

    if_statement: ($) =>
      seq(
        'if',
        field('condition', $.expression),
        'then',
        optional(field('consequence', $.block)),
        repeat(field('alternative', $.elseif_statement)),
        optional(field('alternative', $.else_statement)),
        'end',
      ),
    elseif_statement: ($) =>
      seq(
        'elseif',
        field('condition', $.expression),
        'then',
        optional(field('consequence', $.block)),
      ),
    else_statement: ($) => seq('else', optional(field('body', $.block))),

    for_statement: ($) =>
      seq(
        'for',
        field('clause', choice($.for_generic_clause, $.for_numeric_clause)),
        'do',
        optional(field('body', $.block)),
        'end',
      ),
    for_generic_clause: ($) =>
      seq(commaSep1($.binding), 'in', $.expression_list),
    for_numeric_clause: ($) =>
      seq(
        $.binding,
        '=',
        field('start', $.expression),
        ',',
        field('end', $.expression),
        optional(seq(',', field('step', $.expression))),
      ),

    // name or name: Type, in `local` and `for`
    binding: ($) =>
      seq(field('name', $.identifier), optional(seq(':', field('type', $.type)))),

    variable_declaration: ($) =>
      seq('local', commaSep1($.binding), optional(seq('=', $.expression_list))),

    function_declaration: ($) =>
      seq('function', field('name', $._function_name), $._function_body),
    local_function_declaration: ($) =>
      seq('local', 'function', field('name', $.identifier), $._function_body),
    _function_name: ($) =>
      choice(
        $._function_name_prefix,
        alias($._function_name_method, $.method_index_expression),
      ),
    _function_name_prefix: ($) =>
      choice($.identifier, alias($._function_name_dot, $.dot_index_expression)),
    _function_name_dot: ($) =>
      seq(
        field('table', $._function_name_prefix),
        '.',
        field('field', $.identifier),
      ),
    _function_name_method: ($) =>
      seq(
        field('table', $._function_name_prefix),
        ':',
        field('method', $.identifier),
      ),

    // type Name<T> = ... | export type Name = ... | type function Name() end
    type_definition: ($) =>
      seq(
        optional('export'),
        'type',
        choice(
          seq(
            field('name', $.identifier),
            optional(field('generics', $.generic_parameters)),
            '=',
            optional(choice('|', '&')),
            field('value', $.type),
          ),
          seq('function', field('name', $.identifier), $._function_body),
        ),
      ),

    // ---- Mint: match ------------------------------------------------------

    // match State / case Enum.A, Enum.B / else / end
    match_statement: ($) =>
      seq(
        'match',
        field('subject', $.expression),
        repeat($.case_clause),
        optional($.match_else_clause),
        'end',
      ),
    case_clause: ($) =>
      seq(
        'case',
        commaSep1(field('value', $.expression)),
        optional(field('body', $.block)),
      ),
    match_else_clause: ($) => seq('else', optional(field('body', $.block))),

    // ---- Luau expressions -------------------------------------------------

    expression: ($) =>
      choice(
        $.nil,
        $.false,
        $.true,
        $.number,
        $.string,
        $.vararg_expression,
        $.function_definition,
        $.variable,
        $.function_call,
        $.parenthesized_expression,
        $.table_constructor,
        $.binary_expression,
        $.unary_expression,
        $.cast_expression,
        $.if_expression,
        $.is_expression,
      ),

    nil: (_) => 'nil',
    false: (_) => 'false',
    true: (_) => 'true',

    number: (_) => {
      const decimal_digits = /[0-9][0-9_]*/;
      const exponent = seq(/[eE]/, optional(/[-+]/), decimal_digits);
      const decimal = choice(
        seq(decimal_digits, '.', optional(decimal_digits), optional(exponent)),
        seq('.', decimal_digits, optional(exponent)),
        seq(decimal_digits, optional(exponent)),
      );
      const hex = seq(/0[xX]/, /[a-fA-F0-9_]+/);
      const binary = seq(/0[bB]/, /[01_]+/);
      return token(choice(decimal, hex, binary));
    },

    string: ($) =>
      choice(
        seq(
          '"',
          repeat(
            choice(
              alias($._double_quote_content, $.string_content),
              $.escape_sequence,
            ),
          ),
          '"',
        ),
        seq(
          "'",
          repeat(
            choice(
              alias($._single_quote_content, $.string_content),
              $.escape_sequence,
            ),
          ),
          "'",
        ),
        seq(
          '`',
          repeat(
            choice(
              alias($._interpolated_content, $.string_content),
              $.escape_sequence,
              $.interpolation,
            ),
          ),
          '`',
        ),
        alias($._long_string, $.string_content),
      ),

    escape_sequence: (_) =>
      token.immediate(
        seq(
          '\\',
          choice(
            /[^xuz0-9\r\n]/,
            /\r?\n/,
            /z\s*/,
            /[0-9]{1,3}/,
            /x[0-9a-fA-F]{2}/,
            /u\{[0-9a-fA-F]+\}/,
          ),
        ),
      ),

    interpolation: ($) => seq('{', $.expression, '}'),

    vararg_expression: (_) => '...',

    function_definition: ($) => seq('function', $._function_body),

    _function_body: ($) =>
      seq(
        optional(field('generics', $.generic_parameters)),
        field('parameters', $.parameters),
        optional(seq(':', field('returns', $._return_type))),
        optional(field('body', $.block)),
        'end',
      ),

    parameters: ($) => seq('(', commaSep($.parameter), ')'),

    // name, name: Type, name: Type = default (Mint), ..., ...: Type
    parameter: ($) =>
      choice(
        seq(
          field('name', $.identifier),
          optional(seq(':', field('type', $.type))),
          optional(seq('=', field('default', $.expression))),
        ),
        seq(
          $.vararg_expression,
          optional(
            seq(':', field('type', choice($.type, $.generic_type_pack))),
          ),
        ),
      ),

    _prefix_expression: ($) =>
      prec(1, choice($.variable, $.function_call, $.parenthesized_expression)),

    variable: ($) =>
      choice($.identifier, $.bracket_index_expression, $.dot_index_expression),
    bracket_index_expression: ($) =>
      seq(
        field('table', $._prefix_expression),
        '[',
        field('field', $.expression),
        ']',
      ),
    dot_index_expression: ($) =>
      seq(
        field('table', $._prefix_expression),
        '.',
        field('field', $.identifier),
      ),

    function_call: ($) =>
      seq(
        field('name', choice($._prefix_expression, $.method_index_expression)),
        field('arguments', $.arguments),
      ),
    method_index_expression: ($) =>
      seq(
        field('table', $._prefix_expression),
        ':',
        field('method', $.identifier),
      ),
    arguments: ($) =>
      choice(
        seq('(', commaSep($.expression), ')'),
        $.table_constructor,
        $.string,
      ),

    parenthesized_expression: ($) => seq('(', $.expression, ')'),

    table_constructor: ($) => seq('{', optional($._field_list), '}'),
    _field_list: ($) =>
      seq(sep1($.field, choice(',', ';')), optional(choice(',', ';'))),
    field: ($) =>
      choice(
        seq(
          '[',
          field('name', $.expression),
          ']',
          '=',
          field('value', $.expression),
        ),
        seq(field('name', $.identifier), '=', field('value', $.expression)),
        field('value', $.expression),
      ),

    binary_expression: ($) =>
      choice(
        ...[
          ['or', PREC.OR],
          ['and', PREC.AND],
          ['<', PREC.COMPARE],
          ['<=', PREC.COMPARE],
          ['==', PREC.COMPARE],
          ['~=', PREC.COMPARE],
          ['>=', PREC.COMPARE],
          ['>', PREC.COMPARE],
          ['+', PREC.PLUS],
          ['-', PREC.PLUS],
          ['*', PREC.MULTI],
          ['/', PREC.MULTI],
          ['//', PREC.MULTI],
          ['%', PREC.MULTI],
        ].map(([operator, precedence]) =>
          prec.left(
            precedence,
            seq(
              field('left', $.expression),
              field('operator', operator),
              field('right', $.expression),
            ),
          ),
        ),
        ...[
          ['..', PREC.CONCAT],
          ['^', PREC.POWER],
        ].map(([operator, precedence]) =>
          prec.right(
            precedence,
            seq(
              field('left', $.expression),
              field('operator', operator),
              field('right', $.expression),
            ),
          ),
        ),
      ),

    unary_expression: ($) =>
      prec.left(
        PREC.UNARY,
        seq(
          field('operator', choice('not', '#', '-')),
          field('operand', $.expression),
        ),
      ),

    cast_expression: ($) =>
      prec(
        PREC.CAST,
        seq(field('value', $.expression), '::', field('type', $.type)),
      ),

    if_expression: ($) =>
      prec.right(
        seq(
          'if',
          field('condition', $.expression),
          'then',
          field('consequence', $.expression),
          repeat($.elseif_clause),
          'else',
          field('alternative', $.expression),
        ),
      ),
    elseif_clause: ($) =>
      seq(
        'elseif',
        field('condition', $.expression),
        'then',
        field('consequence', $.expression),
      ),

    // Mint: `value is Class` means `Class.is(value)`
    is_expression: ($) =>
      prec.left(
        PREC.IS,
        seq(field('value', $.expression), 'is', field('class', $.identifier)),
      ),

    // ---- Luau types -------------------------------------------------------

    type: ($) =>
      choice(
        $.type_reference,
        $.typeof_type,
        $.table_type,
        $.function_type,
        $.type_pack,
        $.singleton_type,
        $.optional_type,
        $.union_type,
        $.intersection_type,
      ),

    // number, Player, Module.Type, Array<T>
    type_reference: ($) =>
      prec.right(
        seq(
          optional(seq(field('module', $.identifier), '.')),
          field('name', $.identifier),
          optional(field('arguments', $.type_arguments)),
        ),
      ),
    type_arguments: ($) =>
      seq('<', commaSep($._type_or_pack), '>'),

    typeof_type: ($) => seq('typeof', '(', $.expression, ')'),

    singleton_type: ($) => choice($.string, $.true, $.false, $.nil),

    // { string } | { name: string, [number]: boolean }
    table_type: ($) =>
      seq(
        '{',
        optional(
          choice(
            field('element', $.type),
            seq(
              sep1(choice($.table_property, $.table_indexer), choice(',', ';')),
              optional(choice(',', ';')),
            ),
          ),
        ),
        '}',
      ),
    table_property: ($) =>
      seq(
        optional(field('access', alias($.identifier, $.access_modifier))),
        field('name', $.identifier),
        ':',
        field('type', $.type),
      ),
    table_indexer: ($) =>
      seq(
        optional(field('access', alias($.identifier, $.access_modifier))),
        '[',
        field('key', $.type),
        ']',
        ':',
        field('type', $.type),
      ),

    // (number), (number, string), (name: string, ...any), ()
    type_pack: ($) =>
      seq('(', commaSep(choice($._type_or_pack, $.named_type)), ')'),
    named_type: ($) =>
      seq(field('name', $.identifier), ':', field('type', $.type)),

    function_type: ($) =>
      prec.right(
        TYPE_PREC.FUNCTION,
        seq(
          optional(field('generics', $.generic_parameters)),
          field('parameters', $.type_pack),
          '->',
          field('returns', $._return_type),
        ),
      ),

    optional_type: ($) => prec(TYPE_PREC.OPTIONAL, seq($.type, '?')),
    union_type: ($) => prec.left(TYPE_PREC.UNION, seq($.type, '|', $.type)),
    intersection_type: ($) =>
      prec.left(TYPE_PREC.INTERSECTION, seq($.type, '&', $.type)),

    variadic_type: ($) => prec.right(seq('...', $.type)),
    generic_type_pack: ($) => seq($.identifier, '...'),
    _type_or_pack: ($) =>
      choice($.type, $.variadic_type, $.generic_type_pack),
    _return_type: ($) => $._type_or_pack,

    // <T, U...> and <T = string>
    generic_parameters: ($) => seq('<', commaSep1($.generic_parameter), '>'),
    generic_parameter: ($) =>
      seq(
        field('name', $.identifier),
        optional('...'),
        optional(seq('=', field('default', $._type_or_pack))),
      ),

    // ---- Tokens -----------------------------------------------------------

    identifier: (_) => /[A-Za-z_][A-Za-z0-9_]*/,

    comment: ($) => choice(token(seq('--', /[^\r\n]*/)), $._long_comment),
  },
});
