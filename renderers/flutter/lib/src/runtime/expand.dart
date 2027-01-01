import 'dart:convert';

import 'package:yaml/yaml.dart';

import '../blocks.dart';

const _blocksDirectory = 'app-engine/blocks/';

/// A layout child's own fields, which an included block doesn't take.
const _layoutFields = {'id', 'visible', 'span'};

/// Returns [app] with each `include: app-engine/blocks/<name>.yaml` replaced by that block
/// under `block`, filled in from the including map's other fields: each `{param: <field>}`
/// in the block takes the field's value at that dotted path, and is left out where it isn't
/// set. The including map keeps only its `id`, `visible` and `span` (the layout's fields). Unknown blocks are left as it
/// is, for the renderer to show as unsupported.
Map<String, dynamic> expandBlocks(Map<String, dynamic> app) {
  final copy = jsonDecode(jsonEncode(app)) as Map<String, dynamic>;
  _expand(copy);
  return copy;
}

void _expand(dynamic node) {
  if (node is List) {
    node.forEach(_expand);
    return;
  }
  if (node is! Map<String, dynamic>) return;

  final include = node['include'];
  final name = include is String && include.startsWith(_blocksDirectory)
      ? include.substring(_blocksDirectory.length).replaceAll(RegExp(r'\.yaml$'), '')
      : null;
  final template = predefinedBlocks[name];
  if (template != null) {
    final fields = {
      for (final entry in node.entries)
        if (!_layoutFields.contains(entry.key) && entry.key != 'include') entry.key: entry.value,
    };
    node.removeWhere((key, _) => !_layoutFields.contains(key));
    node['block'] = _fill(jsonDecode(jsonEncode(loadYaml(template))), fields).value;
    return;
  }
  node.values.forEach(_expand);
}

/// Fills [node]'s `{param: <field>}`s from [fields], returning whether to keep it.
({dynamic value, bool keep}) _fill(dynamic node, Map<String, dynamic> fields) {
  if (node is Map<String, dynamic>) {
    final field = node['param'];
    if (node.length == 1 && field is String) {
      dynamic value = fields;
      for (final part in field.split('.')) {
        if (value is! Map || !value.containsKey(part)) return (value: null, keep: false);
        value = value[part];
      }
      return (value: value, keep: true);
    }
    for (final key in node.keys.toList()) {
      final filled = _fill(node[key], fields);
      filled.keep ? node[key] = filled.value : node.remove(key);
    }
  } else if (node is List) {
    for (var i = 0; i < node.length; i++) {
      node[i] = _fill(node[i], fields).value;
    }
  }
  return (value: node, keep: true);
}
