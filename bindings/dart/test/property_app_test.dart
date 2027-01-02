import 'dart:async';
import 'dart:convert';
import 'dart:ffi';
import 'dart:io';

import 'package:meshine_runtime/property_app.dart';
import 'package:meshine_runtime/runtime_session.dart';
import 'package:test/test.dart';

class _Run {
  _Run([this.name = 'app']);

  final String name;
  late final Map<String, dynamic> fixture = jsonDecode(
    File('../../integration/properties/$name.json').readAsStringSync(),
  );
  late Map<String, dynamic> sample = fixture['sample'] ?? {'epoch': 'a', 'revision': 1, 'value': 20};
  PropertyAppState? state;
  int reads = 0;
  int writes = 0;
  bool offline = false;
  bool refuse = false;
  bool down = false;
  final calls = <(String, Object?)>[];
  late final app = PropertyApp(
    id: fixture['id'],
    open: () => RuntimeSession(DynamicLibrary.open(Platform.environment['MESHINE_RUNTIME']!)),
    host: (
      capabilities: () async => down ? throw TimeoutException('Timed out') : fixture['capabilities'],
      manifest: () async => fixture['manifest'],
      invoke: (keyExchange, procedure, payload) async {
        if (offline) throw TimeoutException('Timed out');
        expect(keyExchange, 'org.example.climate.key.exchange');
        if (procedure == 'org.example.climate.runtime.describe') return fixture['catalog'];
        if (procedure.endsWith('.method')) {
          calls.add((procedure, payload));
          if (refuse) throw StateError('Refused');
          sample = {'open': !(sample['open'] as bool)};
          return null;
        }
        expect(procedure, 'org.example.climate.${name != 'app' ? 'status.snapshot' : 'target.property'}');
        if (payload is Map) {
          writes++;
          sample = {'epoch': 'a', 'revision': sample['revision'] + 1, 'value': payload['value']};
        } else {
          reads++;
        }
        return sample;
      },
    ),
    onState: (next) => state = next,
  );

  Future<PropertyReady> open() async {
    app;
    await pumpEventQueue();
    final consent = state as PropertyConsent;
    expect(consent.permission, switch (name) {
      'app' => 'read and change climate',
      'vent' => 'read climate and run its actions',
      _ => 'read climate',
    });
    expect(calls, isEmpty);
    expect(reads, 0);
    consent.allow();
    await pumpEventQueue();
    return state as PropertyReady;
  }
}

void main() {
  Map<String, dynamic> edit(int value) => {'op': 'edit', 'model': 'room.target', 'value': value};

  test('edits reach the provider until access is revoked', () async {
    final run = _Run();
    (await run.open()).send(edit(25));
    await pumpEventQueue();
    final ready = run.state as PropertyReady;
    expect(ready.tree['Slider']['value'], 25);
    run.fixture['capabilities'][1]['enabled'] = false;
    ready.send(edit(28));
    await pumpEventQueue();
    expect(run.state, isA<PropertyFailed>());
    expect(run.writes, 1);
  });

  test('failures recover until the connection stays down', () async {
    late void Function() tick;
    await runZoned(
      () async {
        final run = _Run();
        await run.open();
        run.offline = true;
        tick();
        await pumpEventQueue();
        expect(run.state, isA<PropertyLoading>());
        run.offline = false;
        tick();
        await pumpEventQueue();
        expect(run.state, isA<PropertyReady>());

        run.offline = true;
        for (var i = 0; i < 16; i++) {
          tick();
          await pumpEventQueue();
        }
        expect(run.state, isA<PropertyLoading>());
        tick();
        expect(run.state, isA<PropertyFailed>());
      },
      zoneSpecification: ZoneSpecification(
        createPeriodicTimer: (self, parent, zone, period, callback) {
          final timer = parent.createPeriodicTimer(zone, const Duration(days: 1), callback);
          tick = () => callback(timer);
          return timer;
        },
      ),
    );
  });

  test('an app with only actions ends when the connection stays down', () async {
    late void Function() tick;
    await runZoned(
      () async {
        final run = _Run('vent');
        (run.fixture['catalog'][0] as Map).remove('snapshot');
        (run.fixture['catalog'][0]['service'] as Map).remove('properties');
        run.fixture['manifest']['screens']['main']['body'] = {
          'type': 'button',
          'id': 'open',
          'text': 'Open',
          'on': {'click': 'vent.open(50)'},
        };
        run.app;
        await pumpEventQueue();
        final consent = run.state as PropertyConsent;
        expect(consent.permission, 'run climate actions');
        consent.allow();
        for (final (down, polls) in [(true, 10), (false, 1), (true, 15)]) {
          run.down = down;
          for (var i = 0; i < polls; i++) {
            tick();
            await pumpEventQueue();
          }
          expect(run.state, isA<PropertyReady>());
        }
        tick();
        expect(run.state, isA<PropertyFailed>());
      },
      zoneSpecification: ZoneSpecification(
        createPeriodicTimer: (self, parent, zone, period, callback) {
          final timer = parent.createPeriodicTimer(zone, const Duration(days: 1), callback);
          tick = () => callback(timer);
          return timer;
        },
      ),
    );
  });

  test('closing drops edits and setup still in flight', () async {
    final run = _Run();
    final ready = await run.open();
    ready.send(edit(28));
    run.app.close();
    await pumpEventQueue();
    ready.send(edit(29));
    await pumpEventQueue();
    expect(run.writes, 0);

    final early = _Run();
    early.app.close();
    await pumpEventQueue();
    expect(early.state, isA<PropertyLoading>());
  });

  test('a read-only service shows its snapshot', () async {
    final run = _Run('status');
    final ready = await run.open();
    expect(ready.tree['Column'][1]['Keyed']['child']['Text'], 'Lab: 21');
    run.app.close();
  });

  test('an action runs once, shows failures and refreshes values', () async {
    final run = _Run('vent');
    (await run.open()).send({'op': 'click', 'id': 'open'});
    Map<String, dynamic> button() => (run.state as PropertyReady).tree['Column'][0]['Button'];
    expect(button()['status'], 'Pending');
    await pumpEventQueue();
    expect(run.calls.single.$1, 'org.example.climate.vent.open.method');
    expect(run.calls.single.$2, [50]);
    expect(button()['text'], 'Close');
    run.refuse = true;
    (run.state as PropertyReady).send({'op': 'click', 'id': 'close'});
    await pumpEventQueue();
    expect(button()['status'], {'Error': 'The action failed or timed out.'});
    run.fixture['capabilities'][1]['enabled'] = false;
    (run.state as PropertyReady).send({'op': 'click', 'id': 'close'});
    await pumpEventQueue();
    expect(run.state, isA<PropertyFailed>());
    expect(run.calls, hasLength(2));
  });

  test('each capability uses its own provider and an optional one can be missing', () async {
    for (final (lamps, broken) in [(true, false), (false, false), (true, true)]) {
      final Map<String, dynamic> fixture = jsonDecode(
        File('../../integration/properties/several.json').readAsStringSync(),
      );
      fixture['capabilities'][3]['enabled'] = lamps;
      final invoked = <String>[];
      late PropertyAppState state;
      final app = PropertyApp(
        id: fixture['id'],
        open: () => RuntimeSession(DynamicLibrary.open(Platform.environment['MESHINE_RUNTIME']!)),
        host: (
          capabilities: () async => fixture['capabilities'],
          manifest: () async => fixture['manifest'],
          invoke: (keyExchange, procedure, payload) async {
            expect(procedure, startsWith(keyExchange.replaceFirst('key.exchange', '')));
            invoked.add(procedure);
            if (broken && keyExchange.contains('lamps')) throw TimeoutException('Timed out');
            return fixture['providers'][procedure] ?? {'epoch': 'a', 'revision': 1, 'value': 10};
          },
        ),
        onState: (next) => state = next,
      );
      await pumpEventQueue();
      expect(invoked, hasLength(lamps ? 2 : 1));
      (state as PropertyConsent).allow();
      await pumpEventQueue();
      final ready = state as PropertyReady;
      expect(ready.tree['Column'][2]['Row'], hasLength(lamps && !broken ? 4 : 1));
      ready.send({'op': 'click', 'id': 'open'});
      await pumpEventQueue();
      expect(invoked, contains('org.example.climate.vent.open.method'));
      app.close();
    }
  });

  test('an app that requires nothing opens without asking', () async {
    final run = _Run('local');
    run.app;
    await pumpEventQueue();
    (run.state as PropertyReady).send({'op': 'click', 'id': 'add'});
    expect((run.state as PropertyReady).tree['Button']['text'], '1');
    run.app.close();
  });

  test('an app without uses needs updating', () async {
    final run = _Run();
    (run.fixture['manifest'] as Map).remove('uses');
    run.app;
    await pumpEventQueue();
    expect(run.state, isA<PropertyOutdated>());
  });
}
