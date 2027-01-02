import 'dart:ffi' show DynamicLibrary;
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

  testWidgets('the gallery draws every widget and edits its state', (tester) async {
    tester.view.physicalSize = const Size(400, 1400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await mount(tester, '../gallery/screens/home');
    expect(find.text('Hello, world!'), findsOneWidget);
    expect(find.byType(Image), findsOneWidget);
    expect(find.byIcon(Icons.music_note), findsOneWidget);
    expect(tester.getTopLeft(find.text('Apple')).dy, tester.getTopLeft(find.text('Pear')).dy);

    tester.widget<Slider>(find.byType(Slider)).onChanged!(55);
    await tester.pump();
    expect(find.text('Level: 55'), findsOneWidget);
    await tester.tap(find.byType(Switch));
    await tester.pumpAndSettle();
    expect(tester.widget<Switch>(find.byType(Switch)).value, isFalse);
    await tester.tap(find.text('Balanced'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Performance').last);
    await tester.pumpAndSettle();
    expect(find.text('Performance'), findsOneWidget);

    await tester.tap(find.text('Add three'));
    await tester.pumpAndSettle();
    expect(find.text('Add three to the count?'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(find.text('Add one (0 of 5)'), findsOneWidget);
    await tester.tap(find.text('Add three'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Add three').last);
    await tester.pumpAndSettle();
    expect(find.text('Add one (3 of 5)'), findsOneWidget);
    await tester.tap(find.text('Second: 0'));
    await tester.pump();
    expect(find.text('First: 0'), findsOneWidget);
    expect(find.text('Second: 1'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  Widget host(Map<String, dynamic> tree) => MaterialApp(
    home: Scaffold(
      body: Padding(
        padding: const EdgeInsets.all(16),
        child: RuntimeTree(tree: tree, onCommand: (_) {}),
      ),
    ),
  );

  testWidgets('a running action disables its button and a failure shows below it', (tester) async {
    Map<String, dynamic> button(Object status) => {
      'Button': {'id': 'go', 'text': 'Go', 'disabled': false, 'status': status},
    };
    bool enabled() => tester.widget<ButtonStyleButton>(find.bySubtype<ButtonStyleButton>()).enabled;
    await tester.pumpWidget(host(button('Pending')));
    expect(enabled(), isFalse);
    await tester.pumpWidget(host(button({'Error': 'Jammed'})));
    expect(enabled(), isTrue);
    expect(find.text('Jammed'), findsOneWidget);
  });

  testWidgets('a square grid makes tiles and lets a widget span columns', (tester) async {
    Map<String, dynamic> button(String id) => {
      'Button': {'id': id, 'text': id, 'disabled': false, 'icon': 'lock'},
    };
    await tester.pumpWidget(
      host({
        'Grid': {
          'columns': 2,
          'square': true,
          'children': [button('a'), button('wide')],
          'spans': [1, 2],
        },
      }),
    );
    Size size(String id) => tester.getSize(find.widgetWithText(ElevatedButton, id));
    expect(size('a'), const Size(194, 194));
    expect(size('wide').width, 400);
    expect(size('wide').height, lessThan(100));
    expect(tester.takeException(), isNull);
  });

  testWidgets('a card fills its tile and centers its content', (tester) async {
    Map<String, dynamic> card(String text) => {
      'Card': [
        {'Text': text},
      ],
    };
    await tester.pumpWidget(
      host({
        'Grid': {
          'columns': 2,
          'square': true,
          'children': [
            {
              'Keyed': {'key': 'k', 'child': card('tile')},
            },
            card('wide'),
          ],
          'spans': [1, 2],
        },
      }),
    );
    final tile = tester.getRect(find.widgetWithText(Card, 'tile'));
    expect(tile.size, const Size(194, 194));
    expect(tester.getCenter(find.text('tile')), tile.center);
    final wide = tester.getRect(find.widgetWithText(Card, 'wide'));
    expect(wide.width, 400);
    expect(wide.height, lessThan(100));
    expect(tester.takeException(), isNull);
  });

  testWidgets('only buttons and cards fill their tile', (tester) async {
    await tester.pumpWidget(
      host({
        'Grid': {
          'columns': 2,
          'square': true,
          'children': [
            {
              'Progress': {'value': 40},
            },
            {
              'Component': {
                'id': 'c',
                'child': {
                  'Button': {'id': 'a', 'text': 'a', 'disabled': false},
                },
              },
            },
          ],
        },
      }),
    );
    expect(tester.getSize(find.byType(LinearProgressIndicator)), const Size(194, 4));
    expect(tester.getSize(find.byType(ElevatedButton)), const Size(194, 194));
  });

  testWidgets('a pending switch keeps its place in a row', (tester) async {
    Map<String, dynamic> row([String? status]) => {
      'Row': [
        {
          'Switch': {'id': 0, 'model': 'fan.on', 'label': 'On', 'value': true, 'status': ?status},
        },
        {'Text': 'Beside'},
      ],
    };
    await tester.pumpWidget(host(row()));
    final place = tester.getTopLeft(find.text('Beside'));
    await tester.pumpWidget(host(row('Pending')));
    expect(tester.getTopLeft(find.text('Beside')), place);
  });

  testWidgets('a switch and a select show their status', (tester) async {
    Map<String, dynamic> tree(bool value, int selected, [Object? status]) => {
      'Column': [
        {
          'Switch': {'id': 0, 'model': 'fan.on', 'label': 'On', 'value': value, 'status': ?status},
        },
        {
          'Select': {
            'id': 1,
            'model': 'fan.mode',
            'label': 'Mode',
            'selected': selected,
            'options': [
              {'label': 'Quiet', 'value': 'quiet'},
              {'label': 'Fast', 'value': 'fast'},
            ],
            'status': ?status,
          },
        },
      ],
    };
    Switch toggle() => tester.widget(find.byType(Switch));
    await tester.pumpWidget(host(tree(false, 0, 'Stale')));
    expect(toggle().onChanged, isNull);
    await tester.tap(find.text('Quiet'), warnIfMissed: false);
    await tester.pump();
    expect(find.text('Fast').hitTestable(), findsNothing);
    await tester.pumpWidget(host(tree(true, 1, 'Pending')));
    expect(toggle().value, isTrue);
    expect(toggle().onChanged, isNotNull);
    expect(find.text('Fast').hitTestable(), findsOneWidget);
    await tester.pumpWidget(host(tree(false, 0, {'Error': 'Jammed'})));
    expect(find.text('Jammed'), findsNWidgets(2));
    expect(find.text('Quiet').hitTestable(), findsOneWidget);
  });

  testWidgets('a button fills a grid cell but not a column', (tester) async {
    Map<String, dynamic> button(String id) => {
      'Button': {'id': id, 'text': id, 'disabled': false},
    };
    await tester.pumpWidget(
      host({
        'Column': [
          button('a'),
          {
            'Grid': {
              'columns': 2,
              'children': [button('b')],
            },
          },
        ],
      }),
    );
    double width(String id) => tester.getSize(find.widgetWithText(ElevatedButton, id)).width;
    expect(width('a'), lessThan(200));
    expect(width('b'), (800 - 32 - 12) / 2);
  });

  testWidgets('narrow and nested grids still lay out', (tester) async {
    tester.view.physicalSize = const Size(360, 800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    Map<String, dynamic> grid(Map<String, dynamic> child) => {
      'Grid': {
        'columns': 6,
        'children': [child],
      },
    };
    await tester.pumpWidget(
      host({
        'Column': [
          grid({
            'Switch': {'id': 0, 'model': 'on', 'label': 'On', 'value': true},
          }),
          grid(grid({'Text': 'A'})),
        ],
      }),
    );
    expect(tester.takeException(), isNull);
    expect(find.text('On'), findsOneWidget);
  });

  testWidgets('images keep their bytes between trees and fall back to their text', (tester) async {
    Map<String, dynamic> image(String data) => {
      'Image': {'src': 'data:image/png;base64,$data', 'alt': 'Photo'},
    };
    await tester.pumpWidget(host(image('iVBORw==')));
    final first = tester.widget<Image>(find.byType(Image)).image;
    await tester.pumpWidget(host(image('iVBORw==')));
    expect(tester.widget<Image>(find.byType(Image)).image, first);
    // Dart rejects these padding bits, unlike browsers.
    await tester.pumpWidget(host(image('iVBORx==')));
    expect(tester.takeException(), isNull);
    expect(find.text('Photo'), findsOneWidget);
  });

  testWidgets('a button that changes while its question is open sends nothing', (tester) async {
    final commands = <Map<String, dynamic>>[];
    Widget view({bool disabled = false, String confirm = 'Sure?'}) => MaterialApp(
      home: RuntimeTree(
        tree: {
          'Button': {'id': 'go', 'text': 'Go', 'confirm': confirm, 'disabled': disabled},
        },
        onCommand: commands.add,
      ),
    );
    for (final changed in [view(disabled: true), view(confirm: 'Really?')]) {
      await tester.pumpWidget(view());
      await tester.tap(find.text('Go'));
      await tester.pumpAndSettle();
      await tester.pumpWidget(changed);
      await tester.tap(find.text('Go').last);
      await tester.pumpAndSettle();
      expect(commands, isEmpty);
    }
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
