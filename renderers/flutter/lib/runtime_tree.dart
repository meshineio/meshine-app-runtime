import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import 'package:flutter/material.dart';

import 'src/icons.dart';

const _gap = 12.0;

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
          spacing: _gap,
          children: [for (final child in data as List) _draw(child as Map<String, dynamic>)],
        );
      case 'Row':
        return Wrap(
          spacing: _gap,
          runSpacing: _gap,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [for (final child in data as List) _draw(child as Map<String, dynamic>)],
        );
      case 'Grid':
        final columns = data['columns'] as int;
        final children = [for (final child in data['children'] as List) _draw(child as Map<String, dynamic>)];
        return LayoutBuilder(
          builder: (context, constraints) {
            // The gaps alone can be wider than a nested grid.
            final width = max(0.0, ((constraints.maxWidth - _gap * (columns - 1)) / columns).floorToDouble());
            return Wrap(
              spacing: _gap,
              runSpacing: _gap,
              children: [for (final child in children) SizedBox(key: child.key, width: width, child: child)],
            );
          },
        );
      case 'Icon':
        return Icon(manifestIcons[data]);
      case 'Image':
        return _RuntimeImage(src: data['src'] as String, alt: data['alt'] as String);
      case 'Component':
        return KeyedSubtree(key: ValueKey('component:${data["id"]}'), child: _draw(data['child']));
      case 'Keyed':
        return KeyedSubtree(key: ValueKey('row:${data["key"]}'), child: _draw(data['child']));
      case 'Text':
        return Text(data as String);
      case 'Button':
        return _RuntimeButton(
          key: ValueKey('button:${data["id"]}'),
          data: data,
          onActivate: () => onCommand({'op': 'click', 'id': data['id']}),
        );
      case 'Switch':
        final value = data['value'] as bool;
        final status = data['status'];
        final stale = status == 'Stale';
        void change(bool value) => onCommand({'op': 'edit', 'model': data['model'], 'value': value});
        // Unlike a list tile, this fits a narrow grid cell.
        return _withStatus(
          ValueKey('switch:${data["id"]}'),
          status,
          MergeSemantics(
            child: InkWell(
              canRequestFocus: false,
              onTap: stale ? null : () => change(!value),
              child: Wrap(
                spacing: _gap,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  Switch(value: value, onChanged: stale ? null : change),
                  Text(data['label'] as String),
                ],
              ),
            ),
          ),
        );
      case 'Select':
        final options = data['options'] as List;
        final status = data['status'];
        return _withStatus(
          ValueKey('select:${data["id"]}'),
          status,
          DropdownButtonFormField<int>(
            isExpanded: true,
            initialValue: data['selected'] as int?,
            decoration: InputDecoration(labelText: data['label'] as String, border: const OutlineInputBorder()),
            items: [
              for (final (i, option) in options.indexed)
                DropdownMenuItem(value: i, child: Text(option['label'] as String)),
            ],
            onChanged: status == 'Stale'
                ? null
                : (i) => onCommand({'op': 'edit', 'model': data['model'], 'value': options[i!]['value']}),
          ),
        );
      case 'Progress':
        return LinearProgressIndicator(value: ((data['value'] as int) / 100).clamp(0.0, 1.0));
      case 'Slider':
        final status = data['status'];
        final label = data['label'] as String?;
        final min = data['min'] as int;
        final max = data['max'] as int;
        final step = data['step'] as int? ?? 1;
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          key: ValueKey('slider:${data["id"]}'),
          mainAxisSize: MainAxisSize.min,
          children: [
            if (label != null) Text(label),
            Slider(
              value: (data['value'] as int).clamp(min, max).toDouble(),
              semanticFormatterCallback: (_) => data['value'].toString(),
              min: min.toDouble(),
              max: max.toDouble(),
              divisions: step == 1 ? null : (max - min) ~/ step,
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

  // The control keeps its place, so a menu or animation survives a status change.
  Widget _withStatus(Key key, Object? status, Widget control) => Column(
    key: key,
    crossAxisAlignment: CrossAxisAlignment.start,
    mainAxisSize: MainAxisSize.min,
    children: [
      control,
      if (status is Map) Semantics(liveRegion: true, child: Text(status['Error'] as String)),
    ],
  );

  @override
  // Sliders need an ink surface from this Material library, whichever one the host uses.
  Widget build(BuildContext context) => Material(type: MaterialType.transparency, child: _draw(tree));
}

/// Sends the click, after asking when the button has a question.
class _RuntimeButton extends StatefulWidget {
  const _RuntimeButton({super.key, required this.data, required this.onActivate});

  final Map<String, dynamic> data;
  final VoidCallback onActivate;

  @override
  State<_RuntimeButton> createState() => _RuntimeButtonState();
}

class _RuntimeButtonState extends State<_RuntimeButton> {
  bool get _blocked => widget.data['disabled'] as bool || widget.data['status'] == 'Pending';

  Future<void> _press() async {
    final question = widget.data['confirm'] as String?;
    if (question != null) {
      final confirmed = await showDialog<bool>(
        context: context,
        builder: (context) => AlertDialog(
          content: Text(question),
          actions: [
            TextButton(onPressed: () => Navigator.pop(context), child: const Text('Cancel')),
            TextButton(onPressed: () => Navigator.pop(context, true), child: Text(widget.data['text'] as String)),
          ],
        ),
      );
      // The button can be removed, disabled or ask something else while the question is open.
      if (confirmed != true || !mounted || _blocked || widget.data['confirm'] != question) {
        return;
      }
    }
    widget.onActivate();
  }

  @override
  Widget build(BuildContext context) {
    final icon = manifestIcons[widget.data['icon']];
    final status = widget.data['status'];
    return LayoutBuilder(
      builder: (context, constraints) => Column(
        // Fill the width of a grid cell.
        crossAxisAlignment: constraints.hasTightWidth ? CrossAxisAlignment.stretch : CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          ElevatedButton.icon(
            onPressed: _blocked ? null : _press,
            icon: icon == null ? null : Icon(icon),
            label: Text(widget.data['text'] as String),
          ),
          if (status is Map) Semantics(liveRegion: true, child: Text(status['Error'] as String)),
        ],
      ),
    );
  }
}

/// Keeps the decoded bytes, so a new tree doesn't restart an animation.
class _RuntimeImage extends StatefulWidget {
  const _RuntimeImage({required this.src, required this.alt});

  final String src;
  final String alt;

  @override
  State<_RuntimeImage> createState() => _RuntimeImageState();
}

class _RuntimeImageState extends State<_RuntimeImage> {
  Uint8List? _bytes;

  @override
  void initState() {
    super.initState();
    _decode();
  }

  @override
  void didUpdateWidget(_RuntimeImage old) {
    super.didUpdateWidget(old);
    if (widget.src != old.src) _decode();
  }

  void _decode() {
    try {
      _bytes = widget.src.isEmpty ? null : base64Decode(widget.src.substring(widget.src.indexOf(',') + 1));
    } on FormatException {
      _bytes = null;
    }
  }

  @override
  Widget build(BuildContext context) {
    final bytes = _bytes;
    if (bytes == null) return Text(widget.alt);
    return Image.memory(
      bytes,
      semanticLabel: widget.alt,
      gaplessPlayback: true,
      errorBuilder: (_, _, _) => Text(widget.alt),
    );
  }
}
