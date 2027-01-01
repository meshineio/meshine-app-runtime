import 'dart:convert';
import 'dart:ffi';

import 'package:ffi/ffi.dart';

/// A single Rust screen. The owner must dispose the session when it unmounts.
final class RuntimeSession {
  final Pointer<Void> Function() _create;
  final Pointer<Utf8> Function(Pointer<Void>, Pointer<Utf8>) _send;
  final void Function(Pointer<Utf8>) _freeString;
  final void Function(Pointer<Void>) _free;
  late Pointer<Void> _handle;

  RuntimeSession(DynamicLibrary library)
    : _create = library.lookupFunction<Pointer<Void> Function(), Pointer<Void> Function()>('meshine_new'),
      _send = library
          .lookupFunction<
            Pointer<Utf8> Function(Pointer<Void>, Pointer<Utf8>),
            Pointer<Utf8> Function(Pointer<Void>, Pointer<Utf8>)
          >('meshine_send'),
      _freeString = library.lookupFunction<Void Function(Pointer<Utf8>), void Function(Pointer<Utf8>)>(
        'meshine_free_string',
      ),
      _free = library.lookupFunction<Void Function(Pointer<Void>), void Function(Pointer<Void>)>('meshine_free') {
    _handle = _create();
  }

  Map<String, dynamic> send(Map<String, dynamic> command) {
    if (_handle == nullptr) throw StateError('Session disposed');
    final op = command['op'];
    final fallback = switch (op) {
      'snapshot' => {'op': op, 'alias': command['alias'], 'values': null},
      'observe' => {'op': op, 'model': command['model'], 'value': null},
      'finish_call' => {
        'op': op,
        'id': command['id'],
        'result': {'Err': 'Result unavailable'},
      },
      'finish_write' || 'finish_property' => {'op': op, 'id': command['id'], 'result': null},
      _ => null,
    };
    String input;
    try {
      input = jsonEncode(command);
      if (fallback != null && utf8.encode(input).length > 1048576) input = jsonEncode(fallback);
    } on StackOverflowError {
      if (fallback == null) rethrow;
      input = jsonEncode(fallback);
    } on JsonUnsupportedObjectError {
      if (fallback == null) rethrow;
      input = jsonEncode(fallback);
    }
    var response = _invoke(input);
    if (response['invalid_command'] == true && fallback != null) {
      response = _invoke(jsonEncode(fallback));
    }
    if (response.containsKey('error')) throw StateError(response['error'] as String);
    return response;
  }

  Map<String, dynamic> _invoke(String json) {
    final input = json.toNativeUtf8();
    try {
      final result = _send(_handle, input);
      if (result == nullptr) throw StateError('Native command failed');
      try {
        return jsonDecode(result.toDartString()) as Map<String, dynamic>;
      } finally {
        _freeString(result);
      }
    } finally {
      malloc.free(input);
    }
  }

  void dispose() {
    if (_handle == nullptr) return;
    _free(_handle);
    _handle = nullptr;
  }
}

/// Routes come from the host's grants, never the screen.
Future<Map<String, dynamic>> completeProperty(
  Map<String, dynamic> request,
  Map<String, Future<Object?> Function(Map<String, dynamic>?)> routes,
) async {
  Object? result;
  try {
    final invoke = routes[request['model']];
    if (invoke != null) result = await invoke(request['payload'] as Map<String, dynamic>?);
  } catch (_) {
    // An uncertain write must be refreshed, never retried.
  }
  return {'op': 'finish_property', 'id': request['id'], 'result': result};
}

Map<String, Future<Object?> Function(Map<String, dynamic>?)> propertyRoutes(
  Map<String, dynamic> response,
  Future<Object?> Function(String capability, String route, Map<String, dynamic>? payload) invoke,
) {
  final routes = response['routes'] as Map<String, dynamic>;
  return routes.map(
    (model, target) => MapEntry(model, (payload) => invoke(target['capability'], target['route'], payload)),
  );
}
