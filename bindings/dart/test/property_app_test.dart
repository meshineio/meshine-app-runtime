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
  late final app = PropertyApp(
    id: fixture['id'],
    open: () => RuntimeSession(DynamicLibrary.open(Platform.environment['MESHINE_RUNTIME']!)),
    host: (
      capabilities: () async => fixture['capabilities'],
      manifest: () async => fixture['manifest'],
      invoke: (keyExchange, procedure, payload) async {
        expect(keyExchange, 'org.example.climate.key.exchange');
        if (procedure == 'org.example.climate.runtime.describe') return fixture['catalog'];
        expect(procedure, 'org.example.climate.${name == 'status' ? 'status.snapshot' : 'target.property'}');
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
    expect(consent.capability, 'climate');
    expect(consent.writable, name == 'app');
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
}
