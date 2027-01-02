import 'dart:typed_data';

import 'package:flutter/material.dart';

import 'icons.dart';

/// Loads one of the app's own files from the desktop, such as an icon, by its path from the
/// app's directory, e.g. `icons/lock.png`.
typedef ManifestFileLoader = Future<Uint8List> Function(String path);

/// Shows a manifest [icon]: a name from [manifestIcons], such as play_arrow; an https URL; or
/// one of the app's own PNG files, by its path from the app's directory, loaded from the
/// desktop with [loadFile]. Anything else, or an image that fails to load, shows [fallback].
class ManifestIcon extends StatefulWidget {
  const ManifestIcon({
    super.key,
    required this.icon,
    this.loadFile,
    this.size = 32,
    this.fallback = const Icon(Icons.widgets_outlined, size: 32),
  });

  final String? icon;
  final ManifestFileLoader? loadFile;
  final double size;
  final Widget fallback;

  @override
  State<ManifestIcon> createState() => _ManifestIconState();
}

class _ManifestIconState extends State<ManifestIcon> {
  /// The app file being shown and its load, kept while [ManifestIcon.icon] stays the same.
  String? _file;
  Future<Uint8List>? _loading;

  Future<Uint8List>? _load(String? icon) {
    final loadFile = widget.loadFile;
    if (icon == null || loadFile == null || icon.contains('://') || !icon.endsWith('.png')) return null;
    if (icon != _file) {
      _file = icon;
      _loading = loadFile(icon);
    }
    return _loading;
  }

  @override
  Widget build(BuildContext context) {
    final icon = widget.icon;
    final fallback = widget.fallback;
    final named = manifestIcons[icon];
    if (named != null) return Icon(named, size: widget.size);
    if (icon != null && icon.startsWith('https://')) {
      return Image.network(icon, width: widget.size, height: widget.size, errorBuilder: (_, _, _) => fallback);
    }
    final loading = _load(icon);
    if (loading == null) return fallback;
    return FutureBuilder(
      future: loading,
      builder: (context, snapshot) {
        if (snapshot.hasError) return fallback;
        final data = snapshot.data;
        if (data == null) return SizedBox.square(dimension: widget.size);
        return Image.memory(
          data,
          width: widget.size,
          height: widget.size,
          gaplessPlayback: true,
          errorBuilder: (_, _, _) => fallback,
        );
      },
    );
  }
}
