import 'package:flutter/foundation.dart';

/// One change or action the phone asked for, with what the fake desktop answered.
class CallRecord {
  CallRecord(this.procedure, this.payload, this.result, {this.error});

  final DateTime time = DateTime.now();
  final String procedure;
  final Object? payload;
  final Object? result;
  final String? error;
}

/// Offers Remote Control's services without a desktop and keeps their state, so a tap shows on
/// the next read. It answers the same procedures in the same form as the real provider.
class FakeDesktop extends ChangeNotifier {
  static const keyExchange = '${_prefix}key.exchange';
  static const describe = '${_prefix}runtime.describe';
  static const _prefix = 'com.deskconn.remotecontrol.';
  static const _tracks = [('Midnight City', 'M83'), ('Dreams', 'Fleetwood Mac'), ('Blue Monday', 'New Order')];

  int volume = 45;
  int brightness = 62;
  bool muted = false;
  bool locked = false;
  bool playing = true;
  int track = 0;

  /// Changes and actions so far, the newest last; the oldest drop off past 200. Reads, which
  /// repeat every few seconds, aren't kept.
  final List<CallRecord> calls = [];

  /// Waits a little before answering, as a real desktop would, so loading states show.
  Duration latency = const Duration(milliseconds: 150);

  /// Each writable property's last value read, with its revision.
  final Map<String, (Object, int)> _revisions = {};
  bool _disposed = false;

  /// What each capability offers, as the provider describes it.
  static final List<Map<String, dynamic>> catalog = [
    _level('audio-volume', 'io.meshine.audio/1', 'volume', 'audio.volume.property'),
    _level('brightness', 'io.meshine.display/1', 'brightness', 'screen.brightness.property'),
    {
      'capability': 'audio',
      'service': {
        'id': 'io.meshine.mute/1',
        'properties': {
          'muted': {'type': 'boolean', 'writable': true},
        },
        'methods': {'mute': {}, 'unmute': {}},
      },
      'routes': {'muted': '${_prefix}audio.mute.property'},
      'methods': {'mute': '${_prefix}audio.mute.method', 'unmute': '${_prefix}audio.unmute.method'},
    },
    {
      'capability': 'screen',
      'service': {
        'id': 'io.meshine.lock/1',
        'methods': {'lock': {}},
      },
      'methods': {'lock': '${_prefix}screen.lock.method'},
    },
    {
      'capability': 'screen',
      'service': {
        'id': 'io.meshine.lock-status/1',
        'properties': {
          'locked': {'type': 'boolean'},
        },
      },
      'snapshot': '${_prefix}screen.lock.snapshot',
    },
    {
      'capability': 'media-player',
      'service': {
        'id': 'io.meshine.media/1',
        'properties': {
          for (final name in ['available', 'playing', 'has_art', 'can_play_pause', 'can_next', 'can_previous'])
            name: {'type': 'boolean'},
          for (final name in ['id', 'player', 'title', 'artist', 'album', 'art']) name: {'type': 'string'},
        },
        'methods': {
          for (final name in ['play_pause', 'next', 'previous'])
            name: {
              'args': ['string'],
            },
        },
      },
      'snapshot': '${_prefix}mpris.media.snapshot',
      'methods': {
        'play_pause': '${_prefix}mpris.playpause.method',
        'next': '${_prefix}mpris.next.method',
        'previous': '${_prefix}mpris.previous.method',
      },
    },
  ];

  static Map<String, dynamic> _level(String capability, String service, String name, String route) => {
    'capability': capability,
    'service': {
      'id': service,
      'properties': {
        name: {'type': 'integer', 'writable': true, 'min': 0, 'max': 100, 'unit': 'percent'},
      },
    },
    'routes': {name: '$_prefix$route'},
  };

  /// The capabilities whose services [uses] names, so the preview can offer a switch for each.
  static List<String> capabilitiesFor(Map<String, dynamic> uses) => {
    for (final entry in catalog)
      if (uses.containsValue(entry['service']['id'])) entry['capability'] as String,
  }.toList();

  /// Answers [procedure]. Changes and actions have a [payload]; reads don't.
  Future<Object?> call(String procedure, Object? payload) async {
    await Future<void>.delayed(latency);
    // The preview closed while this call waited: nothing is listening any more.
    if (_disposed) throw StateError('the preview closed');
    Object? result;
    String? error;
    try {
      result = _answer(procedure, payload);
    } catch (e) {
      error = e.toString();
    }
    if (payload != null) {
      calls.add(CallRecord(procedure, payload, result, error: error));
      if (calls.length > 200) calls.removeAt(0);
      notifyListeners();
    }
    if (error != null) throw StateError(error);
    return result;
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }

  void clearCalls() {
    calls.clear();
    notifyListeners();
  }

  /// Unlocks the screen, as the user would at the desktop, to try the lock again.
  void unlock() {
    locked = false;
    notifyListeners();
  }

  Object? _answer(String procedure, Object? payload) {
    final name = procedure.startsWith(_prefix) ? procedure.substring(_prefix.length) : '';
    switch (name) {
      case 'runtime.describe':
        return catalog;
      case 'audio.volume.property':
        return _property(name, payload, () => volume, (value) => volume = value);
      case 'screen.brightness.property':
        return _property(name, payload, () => brightness, (value) => brightness = value);
      case 'audio.mute.property':
        return _property(name, payload, () => muted, (value) => muted = value);
      case 'audio.mute.method':
        muted = true;
        return null;
      case 'audio.unmute.method':
        muted = false;
        return null;
      case 'screen.lock.method':
        locked = true;
        return null;
      case 'screen.lock.snapshot':
        return {'locked': locked};
      case 'mpris.media.snapshot':
        final (title, artist) = _tracks[track];
        return {
          'available': true,
          'playing': playing,
          'has_art': false,
          'can_play_pause': true,
          'can_next': true,
          'can_previous': true,
          'id': 'fake',
          'player': 'Fake player',
          'title': title,
          'artist': artist,
          'album': '',
          'art': '',
        };
      case 'mpris.playpause.method':
        playing = !playing;
        return null;
      case 'mpris.next.method':
        track = (track + 1) % _tracks.length;
        return null;
      case 'mpris.previous.method':
        track = (track - 1) % _tracks.length;
        return null;
    }
    throw ArgumentError('unknown procedure $procedure');
  }

  /// Reads a property, or edits it when [payload] is based on its latest revision.
  Map<String, Object> _property<T extends Object>(
    String name,
    Object? payload,
    T Function() get,
    void Function(T) set,
  ) {
    int revision() {
      final last = _revisions[name];
      if (last != null && last.$1 == get()) return last.$2;
      _revisions[name] = (get(), (last?.$2 ?? 0) + 1);
      return _revisions[name]!.$2;
    }

    var conflict = false;
    if (payload != null) {
      final edit = payload as Map;
      conflict = edit['base_revision'] != revision();
      if (!conflict) set(edit['value'] as T);
    }
    return {'epoch': 'preview', 'revision': revision(), 'value': get(), if (conflict) 'conflict': true};
  }
}
