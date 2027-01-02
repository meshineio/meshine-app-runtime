import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:app_engine/app_engine.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  testWidgets('shows named icons, the app\'s own icon files from the desktop, or https icons', (tester) async {
    final png = base64Decode(
      'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVQI12Ow7f77HwAFkwLF08ImewAAAABJRU5ErkJggg==',
    );
    final loaded = <String>[];
    Future<Uint8List> loadFile(String path) async {
      loaded.add(path);
      if (path != 'icons/ping.png') throw StateError('no file $path');
      return png;
    }

    Future<void> show(String icon) => tester.pumpWidget(
      MaterialApp(
        home: ManifestIcon(key: UniqueKey(), icon: icon, loadFile: loadFile),
      ),
    );

    Image image() => tester.widget<Image>(find.byType(Image));

    await show('star');
    await tester.pump();
    expect(find.byIcon(Icons.star), findsOneWidget);
    expect(find.byType(Image), findsNothing);
    expect(loaded, isEmpty);

    await show('icons/ping.png');
    await tester.pump();
    expect((image().image as MemoryImage).bytes, png);
    expect(loaded, ['icons/ping.png']);

    await show('https://example.com/ping.png');
    await tester.pump();
    expect((image().image as NetworkImage).url, 'https://example.com/ping.png');

    loaded.clear();
    for (final icon in ['icons/missing.png', 'http://example.com/ping.png', 'no_such_icon', 'icons/ping.svg']) {
      await show(icon);
      await tester.pump();
      expect(find.byType(Image), findsNothing, reason: icon);
      expect(find.byIcon(Icons.widgets_outlined), findsOneWidget, reason: icon);
    }
    expect(loaded, ['icons/missing.png']);
  });

  test('named icons are exactly icons/names.txt', () {
    final names = File('../../icons/names.txt')
        .readAsLinesSync()
        .where((line) => !line.startsWith('#'))
        .expand((line) => line.split(' '))
        .where((name) => name.isNotEmpty);
    expect(manifestIcons.keys, orderedEquals(names));
  });
}
