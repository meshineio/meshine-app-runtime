import 'package:flutter/material.dart';

/// Displays a resolved Rust tree. The host owns the session and applies effects.
class RuntimeTree extends StatelessWidget {
  const RuntimeTree({super.key, required this.tree, required this.onCommand});

  final Map<String, dynamic> tree;
  final ValueChanged<Map<String, dynamic>> onCommand;

  Widget _draw(Map<String, dynamic> node) {
    final entry = node.entries.single;
    final data = entry.value;
    switch (entry.key) {
      case 'Column':
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          mainAxisSize: MainAxisSize.min,
          children: [for (final child in data as List) _draw(child as Map<String, dynamic>)],
        );
      case 'Component':
        return KeyedSubtree(key: ValueKey('component:${data["id"]}'), child: _draw(data['child']));
      case 'Keyed':
        return KeyedSubtree(key: ValueKey('row:${data["key"]}'), child: _draw(data['child']));
      case 'Text':
        return Text(data as String);
      case 'Button':
        return ElevatedButton(
          key: ValueKey('button:${data["id"]}'),
          onPressed: data['disabled'] as bool ? null : () => onCommand({'op': 'click', 'id': data['id']}),
          child: Text(data['text'] as String),
        );
      case 'Progress':
        return LinearProgressIndicator(value: ((data['value'] as int) / 100).clamp(0.0, 1.0));
      case 'Slider':
        final status = data['status'];
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          key: ValueKey('slider:${data["id"]}'),
          mainAxisSize: MainAxisSize.min,
          children: [
            Slider(
              value: (data['value'] as int).clamp(data['min'] as int, data['max'] as int).toDouble(),
              semanticFormatterCallback: (_) => data['value'].toString(),
              min: (data['min'] as int).toDouble(),
              max: (data['max'] as int).toDouble(),
              onChanged: status == 'Stale'
                  ? null
                  : (value) => onCommand({'op': 'edit', 'model': data['model'], 'value': value.round()}),
            ),
            if (status == 'Pending') const LinearProgressIndicator(),
            if (status is Map) Text(status['Error'] as String),
          ],
        );
      default:
        throw FormatException('Unknown runtime node ${entry.key}');
    }
  }

  @override
  // Sliders need an ink surface from this Material library, whichever one the host uses.
  Widget build(BuildContext context) => Material(type: MaterialType.transparency, child: _draw(tree));
}
