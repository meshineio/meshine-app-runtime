import 'dart:ffi';
import 'dart:io';

import 'package:meshine_runtime/runtime_session.dart';
import 'package:app_engine/runtime_tree.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  Future<void Function(Map<String, dynamic>)> mount(WidgetTester tester, String name) async {
    final session = RuntimeSession(DynamicLibrary.open(Platform.environment['MESHINE_RUNTIME']!));
    addTearDown(session.dispose);
    final yaml = File('../../examples/runtime/$name.yaml').readAsStringSync();
    final tree = ValueNotifier(session.send({'op': 'load', 'yaml': yaml})['tree'] as Map<String, dynamic>);
    addTearDown(tree.dispose);
    void send(Map<String, dynamic> command) {
      tree.value = session.send(command)['tree'];
    }

    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: ValueListenableBuilder(
            valueListenable: tree,
            builder: (context, value, _) => RuntimeTree(tree: value, onCommand: send),
          ),
        ),
      ),
    );
    return send;
  }

  testWidgets('counter sends clicks to Rust', (tester) async {
    await mount(tester, 'counter');
    expect(find.text('Count: 0'), findsOneWidget);
    await tester.tap(find.text('Increment'));
    await tester.pump();
    expect(find.text('Count: 1'), findsOneWidget);
  });

  testWidgets('rows retain identity across reorder and use current values', (tester) async {
    final send = await mount(tester, 'list');
    final apple = tester.element(find.text('Add Apple'));
    send({
      'op': 'update',
      'name': 'items',
      'value': [
        {'id': 'Pear', 'name': 'Pear', 'price': 2, 'available': true},
        {'id': 'Apple', 'name': 'Apple', 'price': 6, 'available': true},
      ],
    });
    await tester.pump();
    expect(tester.element(find.text('Add Apple')), same(apple));
    expect(tester.getTopLeft(find.text('Add Apple')).dy, greaterThan(tester.getTopLeft(find.text('Add Pear')).dy));
    await tester.tap(find.text('Add Apple'));
    await tester.pump();
    expect(find.text('Total: 6'), findsOneWidget);
    expect(find.text('Free delivery'), findsOneWidget);
  });

  testWidgets('a conditional sibling does not steal button focus', (tester) async {
    final commands = <Map<String, dynamic>>[];
    Widget view(List<String> ids) => MaterialApp(
      home: Scaffold(
        body: RuntimeTree(
          tree: {
            'Column': [
              for (final id in ids)
                {
                  'Button': {'id': id, 'text': id, 'disabled': false},
                },
            ],
          },
          onCommand: commands.add,
        ),
      ),
    );
    await tester.pumpWidget(view(['B', 'C']));
    Focus.of(tester.element(find.text('B'))).requestFocus();
    await tester.pump();
    await tester.pumpWidget(view(['A', 'B', 'C']));
    await tester.pump();
    expect(Focus.of(tester.element(find.text('B'))).hasFocus, isTrue);
    await tester.tap(find.text('B'));
    expect(commands.single, {'op': 'click', 'id': 'B'});
  });

  testWidgets('only the slider thumb is limited to the edit range', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: RuntimeTree(
            tree: {
              'Slider': {'id': 0, 'model': 'audio.volume', 'min': 0, 'max': 80, 'value': 90, 'status': 'Ready'},
            },
            onCommand: (_) {},
          ),
        ),
      ),
    );
    final slider = tester.widget<Slider>(find.byType(Slider));
    expect(slider.value, 80);
    expect(slider.semanticFormatterCallback!(80), '90');
  });
  testWidgets('slider elements follow template IDs even for identical models', (tester) async {
    Widget view(List<int> ids) => MaterialApp(
      home: Scaffold(
        body: RuntimeTree(
          tree: {
            'Column': [
              for (final id in ids)
                {
                  'Slider': {'id': id, 'model': 'audio.volume', 'min': 0, 'max': 100, 'value': 20, 'status': 'Ready'},
                },
            ],
          },
          onCommand: (_) {},
        ),
      ),
    );
    await tester.pumpWidget(view([1, 2]));
    final original = tester.element(find.byType(Slider).first);
    await tester.pumpWidget(view([0, 1, 2]));
    expect(tester.element(find.byType(Slider).at(1)), same(original));
  });
}
