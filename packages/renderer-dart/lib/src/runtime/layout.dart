import 'evaluate.dart';

/// Reads a layout field leniently, as both renderers do: a number or a numeric string, rounded.
/// Null when it's anything else.
int? _layoutNumber(dynamic value) {
  final number = value is num ? value : num.tryParse('${value ?? ''}');
  return number == null || !number.isFinite ? null : number.round();
}

/// A grid's `columns`, clamped to 1 to 6; 2 when missing or invalid.
int gridColumns(dynamic columns) {
  final value = _layoutNumber(columns);
  return value == null ? 2 : value.clamp(1, 6);
}

/// How many of a grid's [columns] a child takes: its `span`, 1 when missing or invalid, at
/// most [columns].
int gridSpan(dynamic span, int columns) {
  final value = _layoutNumber(span);
  return value == null || value < 1 ? 1 : (value > columns ? columns : value);
}

/// Whether a child with [visible] shows, given the renderer's [context].
bool isVisible(dynamic visible, Map<String, dynamic> context) =>
    visible == null || evaluate(visible, {'context': context}) == true;
