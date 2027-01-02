import 'dart:async';

import 'runtime_session.dart';

/// Supplies authenticated calls to one device. Each must enforce a timeout.
typedef PropertyHost = ({
  Future<Object?> Function() capabilities,
  Future<Object?> Function() manifest,

  /// Calls a procedure encrypted with the keys from [keyExchange]. A null payload is empty.
  Future<Object?> Function(String keyExchange, String procedure, Object? payload) invoke,
});

sealed class PropertyAppState {
  const PropertyAppState();
}

final class PropertyLoading extends PropertyAppState {
  const PropertyLoading();
}

final class PropertyFailed extends PropertyAppState {
  const PropertyFailed([this.error]);

  /// What went wrong, for developer tools. Clients only offer a retry.
  final Object? error;
}

/// The app has no `uses`, so it was written for the format this runtime replaced.
final class PropertyOutdated extends PropertyAppState {
  const PropertyOutdated();
}

final class PropertyConsent extends PropertyAppState {
  const PropertyConsent(this.permission, this.allow);

  /// What to ask the user to allow, such as "read and change lights".
  final String permission;
  final void Function() allow;
}

final class PropertyReady extends PropertyAppState {
  const PropertyReady(this.tree, this.send);

  final Map<String, dynamic> tree;
  final void Function(Map<String, dynamic>) send;
}

/// Runs one property app until it fails or the host closes it. Access lasts that long.
final class PropertyApp {
  PropertyApp({required this.id, required RuntimeSession Function() open, required this.host, required this.onState}) {
    unawaited(_prepare(open));
  }

  final String id;
  final PropertyHost host;

  /// Called with each state. The first call can happen before the constructor returns.
  final void Function(PropertyAppState) onState;

  RuntimeSession? _session;

  /// The approved capabilities' key exchanges.
  Map<String, String> _keyExchanges = const {};
  Object? _optional;
  Timer? _timer;
  bool _active = true;

  /// Ends access and frees the session.
  void close() {
    _active = false;
    _timer?.cancel();
    _session?.dispose();
    _session = null;
  }

  void _fail([Object? error]) {
    if (!_active) return;
    close();
    onState(PropertyFailed(error));
  }

  /// Empty for an app that requires nothing.
  Future<List<dynamic>> _check() async {
    final capabilities = await host.capabilities();
    if (!_active) throw StateError('Closed');
    try {
      return _session!.send({
        'op': 'request_access',
        'id': id,
        'capabilities': capabilities,
        'optional': _optional,
      })['access'];
    } catch (e) {
      _fail(e);
      rethrow;
    }
  }

  Future<Object?> _call(String capability, String procedure, Object? payload) async {
    await _check();
    if (!_active) throw StateError('Closed');
    return host.invoke(_keyExchanges[capability]!, procedure, payload);
  }

  Future<void> _prepare(RuntimeSession Function() open) async {
    onState(const PropertyLoading());
    try {
      _session = open();
      final bundle = await host.manifest();
      if (!_active) return;
      if (bundle is Map && bundle['uses'] == null) {
        close();
        return onState(const PropertyOutdated());
      }
      _optional = bundle is Map ? bundle['optional'] : null;
      final access = await _check();
      _keyExchanges = {for (final a in access) a['capability']: a['key_exchange']};
      // Capabilities of one provider share its catalog. Required ones come first.
      final catalogs = {for (final a in access.reversed) a['describe'] as String: a};
      final providers = Map.fromIterables(
        catalogs.keys,
        await Future.wait(
          catalogs.values.map((a) async {
            try {
              return await _call(a['capability'], a['describe'], null);
            } catch (_) {
              if (!a['optional']) rethrow;
              return const [];
            }
          }),
        ),
      );
      if (!_active) return;
      final loaded = _session!.send({'op': 'load_bundle', 'id': id, 'bundle': bundle, 'providers': providers});
      Map<String, Invoke> bind(Map<String, dynamic> targets) => targets.map(
        (name, target) => MapEntry(name, (payload) => _call(target['capability'], target['route'], payload)),
      );
      final routes = bind(loaded['routes']);
      final methods = bind(loaded['methods']);
      if (loaded['permission'] == null) return _start(routes, methods);
      // Nothing is read or run until the user approves.
      onState(PropertyConsent(loaded['permission'], () => _start(routes, methods)));
    } catch (e) {
      _fail(e);
    }
  }

  void _start(Map<String, Invoke> routes, Map<String, Invoke> methods) {
    if (!_active || _timer != null) return;
    var waiting = 0;
    late final Future<void> Function(Map<String, dynamic>) act;
    void send(Map<String, dynamic> command) {
      if (!_active) return;
      try {
        final response = _session!.send(command);
        if (response['properties_ready'] == true) waiting = 0;
        onState(response['properties_ready'] == true ? PropertyReady(response['tree'], send) : const PropertyLoading());
        for (final request in response['properties'] ?? const []) {
          completeProperty(request, routes).then(send);
        }
        for (final call in response['calls']) {
          act(call);
        }
      } catch (e) {
        _fail(e);
      }
    }

    void refresh() {
      for (final model in routes.keys) {
        send({'op': 'poll_property', 'model': model});
      }
    }

    // Runs an action once. Its effect can show in any value.
    act = (call) async {
      Map<String, Object?> result;
      try {
        result = {'Ok': await methods['${call['alias']}.${call['method']}']!(call['args'])};
      } catch (_) {
        result = {'Err': 'The action failed or timed out.'};
      }
      send({'op': 'finish_call', 'id': call['id'], 'result': result});
      refresh();
    };

    void poll() {
      // Short failures recover. After about 30 seconds without a full reading, let the user retry.
      if (waiting++ == 15) return _fail();
      // Without values to read, only confirm that access still holds.
      if (routes.isEmpty) return _check().then((_) => waiting = 0).ignore();
      refresh();
    }

    if (_keyExchanges.isNotEmpty) _timer = Timer.periodic(const Duration(seconds: 2), (_) => poll());
    routes.isEmpty ? send({'op': 'render'}) : poll();
  }
}
