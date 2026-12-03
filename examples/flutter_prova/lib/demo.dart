// Demo jogável mínima: cena simples, entidades movendo, acumulador de tempo com dt fixo e limite de passos por quadro.
// CustomPainter é só prova inicial (não é o renderer final). Sem física, áudio, scripts, WebView ou WASM.
import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';

import 'medicao.dart' show cenaJson;
import 'motor.dart';

/// Passo fixo da simulação (o epsilon garante exatamente 1 passo fixo por chamada de `avancar`).
const double kDtFixo = 1.0 / 60.0;
const double _dtChamada = kDtFixo + 1e-9;

/// Limite de passos por quadro: evita a "espiral da morte" (recuperar tempo atrasado gasta mais tempo ainda).
const int kMaxPassos = 4;

/// Tempo real máximo aceito por quadro (ao voltar de uma pausa, por exemplo).
const double _dtRealMax = 0.25;

const List<int> kCargas = <int>[1000, 5000, 10000];
const Duration _reinicio = Duration(seconds: 45); // as entidades atravessam a tela; a cena recomeça sozinha

class Hud {
  const Hud({
    this.n = 0,
    this.fps = 0,
    this.quadroMs = 0,
    this.quadroP95Ms = 0,
    this.passos = 0,
    this.maxPassos = 0,
    this.saturados = 0,
    this.descartadoS = 0,
    this.passosTotal = 0,
  });
  final int n, passos, maxPassos, saturados, passosTotal;
  final double fps, quadroMs, quadroP95Ms, descartadoS;
}

class Demo {
  Demo(this._provider) {
    SchedulerBinding.instance.addTimingsCallback(_aoTimings);
  }

  final TickerProvider _provider;
  final ValueNotifier<int> repintar = ValueNotifier<int>(0);
  final ValueNotifier<Hud> hud = ValueNotifier<Hud>(const Hud());
  final Stopwatch _rel = Stopwatch()..start();
  final Paint _paint = Paint();

  ui.Image? atlas;
  Float32List? rects;
  Float32List vista = Float32List(0);
  Size tela = const Size(400, 800);
  int carga = 1000;

  Motor? _motor;
  Ticker? _ticker;
  int _ultimoUs = 0;
  double _acc = 0;
  int _ultimaHud = 0;
  int _desdeReinicio = 0;

  // Contadores.
  int _passosTotal = 0, _saturados = 0, _maxPassos = 0, _ultimosPassos = 0;
  double _descartadoS = 0;
  final List<int> _tickUs = []; // intervalos reais entre quadros (janela de 1 s)
  final List<int> _totais = []; // FrameTiming totalSpan (últimos 120)

  Future<void> iniciar(Size t) async {
    tela = t;
    final rec = ui.PictureRecorder();
    Canvas(rec).drawRect(const Rect.fromLTWH(0, 0, 8, 8), Paint()..color = const Color(0xFF40C4FF));
    atlas = await rec.endRecording().toImage(8, 8);
    definirCarga(carga);
    _ticker = _provider.createTicker(_onTick)..start();
  }

  void dispose() {
    SchedulerBinding.instance.removeTimingsCallback(_aoTimings);
    _ticker?.dispose();
    _motor?.liberar();
    _motor = null;
  }

  void _aoTimings(List<ui.FrameTiming> ts) {
    for (final f in ts) {
      _totais.add(f.totalSpan.inMicroseconds);
    }
    if (_totais.length > 120) _totais.removeRange(0, _totais.length - 120);
  }

  /// Alterna a quantidade de entidades (recria a cena; o Motor antigo é liberado antes de a visão antiga deixar de valer).
  void definirCarga(int n) {
    carga = n;
    _motor?.liberar();
    _motor = null;
    vista = Float32List(0);
    final m = Motor.abrir();
    m.iniciar(cenaJson(n, true, tela));
    _motor = m;
    final r = Float32List(n * 4);
    for (var i = 0; i < n; i++) {
      r[i * 4 + 2] = 8;
      r[i * 4 + 3] = 8;
    }
    rects = r;
    _acc = 0;
    _desdeReinicio = _rel.elapsedMicroseconds;
    _passosTotal = 0;
    _saturados = 0;
    _maxPassos = 0;
    _descartadoS = 0;
    _tickUs.clear();
    _ultimoUs = _rel.elapsedMicroseconds;
    repintar.value++;
  }

  void _onTick(Duration _) {
    final m = _motor;
    if (m == null) return;
    final agora = _rel.elapsedMicroseconds;
    if (agora - _desdeReinicio > _reinicio.inMicroseconds) {
      definirCarga(carga);
      return;
    }
    final real = (agora - _ultimoUs) / 1e6;
    _ultimoUs = agora;
    _tickUs.add((real * 1e6).round());
    _acc += min(real, _dtRealMax);

    var passos = 0;
    while (_acc >= kDtFixo && passos < kMaxPassos) {
      final r = m.avancar(_dtChamada);
      if (r < 0) throw ErroMotor('avancar', r);
      _acc -= kDtFixo;
      passos++;
    }
    if (_acc >= kDtFixo) {
      // Dispositivo lento demais: descarta o atraso em vez de tentar recuperá-lo (e mostra isso no HUD).
      _descartadoS += _acc;
      _acc = 0;
      _saturados++;
    }
    _ultimosPassos = passos;
    _passosTotal += passos;
    if (passos > _maxPassos) _maxPassos = passos;
    if (passos > 0) {
      // O buffer só muda quando houve passo; sem passo a visão anterior continua válida.
      final c = m.obter();
      if (c != kOk) throw ErroMotor('obter', c);
      vista = m.vista();
    }
    repintar.value++;
    _atualizarHud(agora);
  }

  void _atualizarHud(int agora) {
    if (agora - _ultimaHud < 250000) return;
    _ultimaHud = agora;
    // FPS: quadros dos últimos ~1 s.
    var soma = 0, k = 0;
    for (var i = _tickUs.length - 1; i >= 0 && soma < 1000000; i--) {
      soma += _tickUs[i];
      k++;
    }
    if (_tickUs.length > 240) _tickUs.removeRange(0, _tickUs.length - 240);
    final fps = soma > 0 ? k * 1e6 / soma : 0.0;
    var med = 0.0, p95 = 0.0;
    if (_totais.isNotEmpty) {
      final s = List<int>.from(_totais)..sort();
      med = s[s.length ~/ 2] / 1000;
      p95 = s[min((0.95 * s.length).floor(), s.length - 1)] / 1000;
    }
    hud.value = Hud(
      n: _motor?.n ?? 0,
      fps: fps,
      quadroMs: med,
      quadroP95Ms: p95,
      passos: _ultimosPassos,
      maxPassos: _maxPassos,
      saturados: _saturados,
      descartadoS: _descartadoS,
      passosTotal: _passosTotal,
    );
  }

  void pintar(Canvas canvas) {
    final at = atlas, rc = rects;
    if (at != null && rc != null && vista.isNotEmpty) {
      canvas.drawRawAtlas(at, vista, rc, null, null, null, _paint);
    }
  }
}

class PintorDemo extends CustomPainter {
  PintorDemo(this.d) : super(repaint: d.repintar);
  final Demo d;

  @override
  void paint(Canvas canvas, Size size) => d.pintar(canvas);

  @override
  bool shouldRepaint(covariant PintorDemo old) => true;
}

class TelaDemo extends StatefulWidget {
  const TelaDemo({super.key});

  @override
  State<TelaDemo> createState() => _TelaDemoState();
}

class _TelaDemoState extends State<TelaDemo> with TickerProviderStateMixin {
  late final Demo demo = Demo(this);
  bool pronto = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (!pronto) {
      pronto = true;
      final t = MediaQuery.of(context).size;
      demo.iniciar(t).then((_) {
        if (mounted) setState(() {});
      });
    }
  }

  @override
  void dispose() {
    demo.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: Stack(children: [
        Positioned.fill(child: CustomPaint(painter: PintorDemo(demo))),
        SafeArea(
          child: Align(
            alignment: Alignment.topLeft,
            child: Container(
              color: const Color(0xCC000000),
              padding: const EdgeInsets.all(6),
              child: ValueListenableBuilder<Hud>(
                valueListenable: demo.hud,
                builder: (_, h, __) {
                  final aviso = h.saturados > 0;
                  return Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text('entidades ${h.n}   FPS ${h.fps.toStringAsFixed(0)}',
                          style: const TextStyle(fontFamily: 'monospace', fontSize: 12)),
                      Text('quadro p50 ${h.quadroMs.toStringAsFixed(1)} ms  p95 ${h.quadroP95Ms.toStringAsFixed(1)} ms',
                          style: const TextStyle(fontFamily: 'monospace', fontSize: 12)),
                      Text('passos/quadro ${h.passos} (máx ${h.maxPassos}, limite $kMaxPassos)  dt fixo 1/60 s',
                          style: const TextStyle(fontFamily: 'monospace', fontSize: 12)),
                      Text(
                        aviso
                            ? 'SATURADO: ${h.saturados} quadros limitados, ${h.descartadoS.toStringAsFixed(2)} s de atraso descartados'
                            : 'sem saturação',
                        style: TextStyle(
                            fontFamily: 'monospace',
                            fontSize: 12,
                            color: aviso ? const Color(0xFFFF8A80) : const Color(0xFFB9F6CA)),
                      ),
                    ],
                  );
                },
              ),
            ),
          ),
        ),
        SafeArea(
          child: Align(
            alignment: Alignment.bottomCenter,
            child: Padding(
              padding: const EdgeInsets.all(12),
              child: Wrap(spacing: 8, children: [
                for (final c in kCargas)
                  ChoiceChip(
                    label: Text('$c'),
                    selected: demo.carga == c,
                    onSelected: (_) => setState(() => demo.definirCarga(c)),
                  ),
                OutlinedButton(onPressed: () => Navigator.of(context).pop(), child: const Text('Voltar')),
              ]),
            ),
          ),
        ),
      ]),
    );
  }
}
