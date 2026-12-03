// Cenários e métricas da prova. CustomPainter é só prova inicial: não é o renderer final da engine.
import 'dart:developer' as dev;
import 'dart:io';
import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'motor.dart';

class Cenario {
  const Cenario(this.nome, this.n, {this.mover = false, this.usaMotor = true});
  final String nome;
  final int n;
  final bool mover;
  final bool usaMotor;
}

/// A e B são linhas de base (tela vazia; motor com cena vazia); C a E têm entidades paradas; F a H se movem.
/// "Típico" = F (1.000 movendo); G e H são cargas maiores.
const List<Cenario> cenarios = <Cenario>[
  Cenario('A tela vazia (sem motor)', 0, usaMotor: false),
  Cenario('B motor com cena vazia', 0),
  Cenario('C 1000 entidades paradas', 1000),
  Cenario('D 5000 entidades paradas', 5000),
  Cenario('E 10000 entidades paradas', 10000),
  Cenario('F 1000 entidades movendo (típico)', 1000, mover: true),
  Cenario('G 5000 entidades movendo', 5000, mover: true),
  Cenario('H 10000 entidades movendo', 10000, mover: true),
];

const Duration kAquecimento = Duration(seconds: 2);
const Duration kMedicao = Duration(seconds: 10);
const double _dt = 1.0 / 60.0 + 1e-9;

String cenaJson(int n, bool mover, Size t) {
  final rnd = Random(7);
  final b = StringBuffer('[');
  final cx = t.width / 2, cy = t.height / 2;
  for (var i = 0; i < n; i++) {
    if (i > 0) b.write(',');
    final x = 12 + rnd.nextDouble() * (t.width - 24);
    final y = 12 + rnd.nextDouble() * (t.height - 24);
    b.write('{"nome":"e","Transform":{"x":${x.toStringAsFixed(2)},"y":${y.toStringAsFixed(2)}}');
    if (mover) {
      // Velocidade suave em direção ao centro: continua na tela durante a medição.
      final vx = (cx - x) * 0.02, vy = (cy - y) * 0.02;
      b.write(',"Velocity":{"vx":${vx.toStringAsFixed(3)},"vy":${vy.toStringAsFixed(3)}}');
    }
    b.write('}');
  }
  b.write(']');
  return b.toString();
}

double _pct(List<int> v, double p) {
  if (v.isEmpty) return double.nan;
  final s = List<int>.from(v)..sort();
  final i = min((p * s.length).floor(), s.length - 1);
  return s[i].toDouble();
}

/// `us` em microssegundos; `ms` mostra milissegundos, senão microssegundos.
String _linha(String nome, List<int> us, {bool ms = false, double? lim1, double? lim2}) {
  if (us.isEmpty) return '  $nome: sem amostras\n';
  final d = ms ? 1000.0 : 1.0;
  String f(double x) => (x / d).toStringAsFixed(ms ? 2 : 1);
  final mx = us.reduce(max).toDouble();
  var s = '  $nome: n ${us.length} p50 ${f(_pct(us, 0.5))} p95 ${f(_pct(us, 0.95))} '
      'p99 ${f(_pct(us, 0.99))} max ${f(mx)} ${ms ? 'ms' : 'µs'}';
  if (lim1 != null) s += ' | >16,7 ms: ${us.where((x) => x > lim1 * 1000).length}';
  if (lim2 != null) s += ' >11,1 ms: ${us.where((x) => x > lim2 * 1000).length}';
  return '$s\n';
}

class _Quadro {
  _Quadro(this.vsync, this.build, this.raster, this.total);
  final int vsync, build, raster, total;
}

class Prova {
  Prova(this._provider) {
    SchedulerBinding.instance.addTimingsCallback(_aoTimings);
  }

  final TickerProvider _provider;
  final ValueNotifier<int> repintar = ValueNotifier<int>(0);
  final Stopwatch _rel = Stopwatch()..start();
  final Paint _paint = Paint();

  ui.Image? atlas;
  Float32List? rects;
  Float32List vista = Float32List(0);
  int n = 0;
  Size tela = const Size(400, 800);

  Motor? _motor;
  bool _coletando = false;
  double _soma = 0; // consome a leitura do buffer (evita que o laço seja descartado)

  final List<int> _tAvancar = [], _rAvancar = [], _tObter = [], _rObter = [];
  final List<int> _tVista = [], _tLeitura = [], _tPaint = [], _tTick = [];
  final List<_Quadro> _quadros = [];

  static const MethodChannel _canal = MethodChannel('dev.motor.prova/bateria');

  void dispose() {
    SchedulerBinding.instance.removeTimingsCallback(_aoTimings);
  }

  Future<void> iniciar() async {
    final rec = ui.PictureRecorder();
    final c = Canvas(rec);
    c.drawRect(const Rect.fromLTWH(0, 0, 8, 8), Paint()..color = const Color(0xFF40C4FF));
    atlas = await rec.endRecording().toImage(8, 8);
  }

  void _aoTimings(List<ui.FrameTiming> ts) {
    for (final t in ts) {
      _quadros.add(_Quadro(
        t.timestampInMicroseconds(ui.FramePhase.vsyncStart),
        t.buildDuration.inMicroseconds,
        t.rasterDuration.inMicroseconds,
        t.totalSpan.inMicroseconds,
      ));
    }
  }

  Future<String> _bateria() async {
    try {
      final r = await _canal.invokeMapMethod<String, dynamic>('estado');
      if (r == null) return 'bateria n/d';
      final t = (r['temperatura_decimos_c'] as int?) ?? -1;
      final plug = (r['plugado'] as int?) ?? 0;
      final status = (r['status'] as int?) ?? -1;
      const nomes = {1: 'desconhecido', 2: 'carregando', 3: 'descarregando', 4: 'não carrega', 5: 'cheia'};
      return 'bateria ${r['nivel']}%, temperatura ${t < 0 ? 'n/d' : '${(t / 10).toStringAsFixed(1)} °C'}, '
          'plugado ${plug == 0 ? 'não' : 'sim ($plug)'}, status ${nomes[status] ?? status}';
    } catch (e) {
      return 'bateria n/d ($e)';
    }
  }

  void _limpar() {
    for (final l in [_tAvancar, _rAvancar, _tObter, _rObter, _tVista, _tLeitura, _tPaint, _tTick]) {
      l.clear();
    }
    _quadros.clear();
  }

  // Um quadro: avançar no Rust, obter o buffer, medir a visão e a leitura; depois pedir repintura.
  void _onTick(Duration _) {
    final t0 = _rel.elapsedMicroseconds;
    final m = _motor;
    if (m != null) {
      final a = _rel.elapsedMicroseconds;
      m.avancar(_dt);
      final b = _rel.elapsedMicroseconds;
      final rustAv = m.tempoNs(0) ~/ 1000;
      final c = _rel.elapsedMicroseconds;
      final cod = m.obter();
      final d = _rel.elapsedMicroseconds;
      final rustOb = m.tempoNs(1) ~/ 1000;
      if (cod != kOk) throw ErroMotor('obter', cod);
      final e = _rel.elapsedMicroseconds;
      final v = m.vista();
      final f = _rel.elapsedMicroseconds;
      var s = 0.0;
      for (var i = 0; i < v.length; i++) {
        s += v[i];
      }
      _soma += s;
      final g = _rel.elapsedMicroseconds;
      if (_coletando) {
        _tAvancar.add(b - a);
        _rAvancar.add(rustAv);
        _tObter.add(d - c);
        _rObter.add(rustOb);
        _tVista.add(f - e);
        _tLeitura.add(g - f);
      }
      vista = v;
      n = m.n;
    }
    repintar.value++;
    if (_coletando) _tTick.add(_rel.elapsedMicroseconds - t0);
  }

  /// Chamado pelo CustomPainter.
  void pintar(Canvas canvas) {
    final a = _rel.elapsedMicroseconds;
    final at = atlas, rc = rects;
    if (at != null && rc != null && n > 0) {
      canvas.drawRawAtlas(at, vista, rc, null, null, null, _paint);
    }
    if (_coletando) _tPaint.add(_rel.elapsedMicroseconds - a);
  }

  double _hz() {
    try {
      return WidgetsBinding.instance.platformDispatcher.views.first.display.refreshRate;
    } catch (_) {
      return 60.0;
    }
  }

  Future<String> executar(void Function(String) status, Size t) async {
    tela = t;
    final hz = _hz();
    final sb = StringBuffer();
    sb.writeln('Prova Flutter + runtime Rust nativo (FFI), sem WebView, sem física/áudio/scripts');
    final m0 = Motor.abrir();
    sb.writeln('ABI nativa v${m0.versaoAbi}, stride ${m0.stride} floats por instância');
    m0.liberar();
    sb.writeln('Sistema: ${Platform.operatingSystem} ${Platform.operatingSystemVersion} | núcleos: ${Platform.numberOfProcessors}');
    sb.writeln('Tela: ${t.width.toStringAsFixed(0)}x${t.height.toStringAsFixed(0)} lógicos, taxa de atualização informada ${hz.toStringAsFixed(0)} Hz');
    sb.writeln('Modo: ${const bool.fromEnvironment('dart.vm.product') ? 'release' : 'debug/profile'} | aquecimento ${kAquecimento.inSeconds} s, medição ${kMedicao.inSeconds} s por cenário');
    final bat0 = await _bateria();
    sb.writeln('ANTES: $bat0');
    sb.writeln('RSS inicial: ${(ProcessInfo.currentRss / 1048576).toStringAsFixed(1)} MB');
    sb.writeln();
    status('Teste de cópia da visão...');
    sb.write(await _testeCopia());
    for (final c in cenarios) {
      status('Medindo: ${c.nome}');
      sb.write(await _rodar(c, hz));
    }
    _motor?.liberar();
    _motor = null;
    sb.writeln('DEPOIS: ${await _bateria()}');
    sb.writeln('RSS final: ${(ProcessInfo.currentRss / 1048576).toStringAsFixed(1)} MB, máximo do processo: ${(ProcessInfo.maxRss / 1048576).toStringAsFixed(1)} MB');
    sb.writeln('Resultado provisório do CustomPainter como prova inicial (não é o renderer final). Soma de controle: ${_soma.toStringAsFixed(0)}.');
    return sb.toString();
  }

  // Responde, com medida, se a visão do Dart copia ou aponta para a memória do Rust.
  Future<String> _testeCopia() async {
    final sb = StringBuffer('== Teste: a visão copia a memória do Rust? ==\n');
    final m = Motor.abrir();
    try {
      m.iniciar(cenaJson(1000, true, tela));
      m.avancar(_dt);
      m.obter();
      final v1 = m.vista();
      final p1 = m.ponteiro;
      final antes = v1[2];
      for (var i = 0; i < 30; i++) {
        m.avancar(_dt);
      }
      m.obter(); // regrava o MESMO buffer; só para este teste lemos a visão antiga (fora do contrato de validade)
      final p2 = m.ponteiro;
      final depois = v1[2];
      sb.writeln('  mesmo endereço nas duas obtenções: ${p1 == p2}; visão antiga viu o conteúdo novo: ${antes != depois} '
          '(sim = a visão aponta para a memória do Rust, não é cópia do lado Dart)');
    } finally {
      m.liberar();
    }
    final g = Motor.abrir();
    try {
      g.iniciar(cenaJson(10000, true, tela));
      g.avancar(_dt);
      g.obter();
      final len = g.n * g.stride;
      const reps = 200;
      var sw = Stopwatch()..start();
      Float32List? v;
      for (var i = 0; i < reps; i++) {
        v = g.vista();
      }
      final tVista = sw.elapsedMicroseconds / reps;
      sw = Stopwatch()..start();
      Float32List? c;
      for (var i = 0; i < reps; i++) {
        c = Float32List.fromList(g.vista());
      }
      final tCopia = sw.elapsedMicroseconds / reps;
      sb.writeln('  $len floats: criar visão ${tVista.toStringAsFixed(2)} µs; copiar com Float32List.fromList ${tCopia.toStringAsFixed(1)} µs '
          '(visão ${v?.length}, cópia ${c?.length})');
    } finally {
      g.liberar();
    }
    sb.writeln();
    return sb.toString();
  }

  Future<String> _rodar(Cenario c, double hz) async {
    _motor?.liberar();
    _motor = null;
    n = 0;
    vista = Float32List(0);
    if (c.usaMotor) {
      final m = Motor.abrir();
      m.iniciar(cenaJson(c.n, c.mover, tela));
      _motor = m;
    }
    final r = Float32List(c.n * 4);
    for (var i = 0; i < c.n; i++) {
      r[i * 4 + 2] = 8;
      r[i * 4 + 3] = 8;
    }
    rects = r;
    final rssIni = ProcessInfo.currentRss;
    final bat0 = await _bateria();
    _limpar();
    _coletando = false;
    final ticker = _provider.createTicker(_onTick)..start();
    await Future<void>.delayed(kAquecimento);
    final ini = dev.Timeline.now;
    _coletando = true;
    await Future<void>.delayed(kMedicao);
    _coletando = false;
    final fim = dev.Timeline.now;
    ticker.stop();
    ticker.dispose();
    await Future<void>.delayed(const Duration(milliseconds: 2500)); // FrameTiming chega em lotes
    final bat1 = await _bateria();
    final rssFim = ProcessInfo.currentRss;

    var qs = _quadros.where((q) => q.vsync >= ini && q.vsync <= fim).toList();
    var aprox = '';
    if (qs.isEmpty) {
      qs = List<_Quadro>.from(_quadros);
      aprox = ' (janela aproximada: relógio do FrameTiming não bateu com o do Dart; inclui aquecimento)';
    }
    final lim2 = hz >= 80 ? 1000.0 / 90.0 : null;
    final sb = StringBuffer('== ${c.nome} ==\n');
    sb.writeln('  entidades: ${c.n}; quadros medidos: ${qs.length} em ${kMedicao.inSeconds} s '
        '(esperado ~${(hz * kMedicao.inSeconds).toStringAsFixed(0)} a ${hz.toStringAsFixed(0)} Hz)$aprox');
    sb.write(_linha('quadro total (FrameTiming totalSpan)', qs.map((q) => q.total).toList(), ms: true, lim1: 16.7, lim2: lim2));
    sb.write(_linha('  construção/build (FrameTiming)', qs.map((q) => q.build).toList(), ms: true));
    sb.write(_linha('  rasterização (FrameTiming)', qs.map((q) => q.raster).toList(), ms: true));
    if (c.usaMotor) {
      sb.write(_linha('update Rust avancar (interno)', _rAvancar));
      sb.write(_linha('chamada FFI avancar (Dart menos Rust)', _diff(_tAvancar, _rAvancar)));
      sb.write(_linha('empacotar Rust (interno)', _rObter));
      sb.write(_linha('chamada FFI obter (Dart menos Rust)', _diff(_tObter, _rObter)));
      sb.write(_linha('criar a visão do buffer (asTypedList)', _tVista));
      sb.write(_linha('ler o buffer inteiro no Dart', _tLeitura));
    }
    sb.write(_linha('CustomPainter.paint (gravar drawRawAtlas)', _tPaint));
    sb.write(_linha('tick completo no Dart (sem build/raster)', _tTick));
    sb.writeln('  memória RSS: início ${(rssIni / 1048576).toStringAsFixed(1)} MB, fim ${(rssFim / 1048576).toStringAsFixed(1)} MB');
    sb.writeln('  antes: $bat0');
    sb.writeln('  depois: $bat1');
    sb.writeln();
    return sb.toString();
  }

  List<int> _diff(List<int> a, List<int> b) {
    final k = min(a.length, b.length);
    return [for (var i = 0; i < k; i++) max(0, a[i] - b[i])];
  }
}

class Pintor extends CustomPainter {
  Pintor(this.p) : super(repaint: p.repintar);
  final Prova p;

  @override
  void paint(Canvas canvas, Size size) => p.pintar(canvas);

  @override
  bool shouldRepaint(covariant Pintor old) => true;
}
