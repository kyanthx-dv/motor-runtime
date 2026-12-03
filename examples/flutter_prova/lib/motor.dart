// Ligação Dart <-> runtime Rust pela ABI nativa (contracts/ABI-NATIVA.md). Só tipos simples cruzam a fronteira.
import 'dart:convert';
import 'dart:ffi';
import 'dart:io';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

const int kOk = 0;

class ErroMotor implements Exception {
  ErroMotor(this.onde, this.codigo);
  final String onde;
  final int codigo;
  @override
  String toString() => 'ErroMotor($onde, código $codigo)';
}

/// Um motor Rust (handle opaco). Não use de mais de uma thread.
class Motor {
  Motor._(this._lib) {
    _m = _novo();
    _outDados = calloc<Pointer<Float>>();
    _outN = calloc<IntPtr>();
    _outGer = calloc<Uint64>();
  }

  /// Windows usa a mesma interface C, só muda o nome do arquivo.
  static Motor abrir() {
    final nome = Platform.isWindows ? 'runtime_ffi.dll' : 'libruntime_ffi.so';
    return Motor._(DynamicLibrary.open(nome));
  }

  final DynamicLibrary _lib;
  late final Pointer<Void> _m;
  late final Pointer<Pointer<Float>> _outDados;
  late final Pointer<IntPtr> _outN;
  late final Pointer<Uint64> _outGer;

  late final int Function() _versao = _lib.lookupFunction<Uint32 Function(), int Function()>(
      'motor_abi_versao',
      isLeaf: true);
  late final int Function() _stride = _lib.lookupFunction<Uint32 Function(), int Function()>(
      'motor_instancias_stride',
      isLeaf: true);
  late final Pointer<Void> Function() _novo =
      _lib.lookupFunction<Pointer<Void> Function(), Pointer<Void> Function()>('motor_novo',
          isLeaf: true);
  late final void Function(Pointer<Void>) _liberar =
      _lib.lookupFunction<Void Function(Pointer<Void>), void Function(Pointer<Void>)>(
          'motor_liberar',
          isLeaf: true);
  late final int Function(Pointer<Void>, Pointer<Uint8>, int) _iniciar = _lib.lookupFunction<
      Int32 Function(Pointer<Void>, Pointer<Uint8>, IntPtr),
      int Function(Pointer<Void>, Pointer<Uint8>, int)>('motor_iniciar', isLeaf: true);
  late final int Function(Pointer<Void>, double) _avancar = _lib.lookupFunction<
      Int32 Function(Pointer<Void>, Double),
      int Function(Pointer<Void>, double)>('motor_avancar', isLeaf: true);
  late final int Function(Pointer<Void>, Pointer<Pointer<Float>>, Pointer<IntPtr>,
      Pointer<Uint64>) _obter = _lib.lookupFunction<
      Int32 Function(Pointer<Void>, Pointer<Pointer<Float>>, Pointer<IntPtr>, Pointer<Uint64>),
      int Function(Pointer<Void>, Pointer<Pointer<Float>>, Pointer<IntPtr>,
          Pointer<Uint64>)>('motor_instancias_obter', isLeaf: true);
  late final int Function(Pointer<Void>) _geracao =
      _lib.lookupFunction<Uint64 Function(Pointer<Void>), int Function(Pointer<Void>)>(
          'motor_instancias_geracao',
          isLeaf: true);
  late final int Function(Pointer<Void>, int) _tempo = _lib.lookupFunction<
      Uint64 Function(Pointer<Void>, Uint32),
      int Function(Pointer<Void>, int)>('motor_ultimo_tempo_ns', isLeaf: true);

  /// Instâncias da última `obter` e geração dela.
  int n = 0;
  int geracao = 0;

  int get versaoAbi => _versao();
  late final int stride = _stride();

  void iniciar(String json) {
    final b = utf8.encode(json);
    final p = malloc<Uint8>(b.isEmpty ? 1 : b.length);
    try {
      p.asTypedList(b.length).setAll(0, b);
      final r = _iniciar(_m, p, b.length);
      if (r != kOk) throw ErroMotor('iniciar', r);
    } finally {
      malloc.free(p);
    }
  }

  /// Passos fixos executados (>= 0) ou código negativo.
  int avancar(double delta) => _avancar(_m, delta);

  /// Empacota e obtém o buffer. Atualiza `n` e `geracao`. A visão de `vista()` só vale até a próxima
  /// chamada que mude a cena (`avancar`, `iniciar`, outra `obter`) ou `liberar`.
  int obter() {
    final r = _obter(_m, _outDados, _outN, _outGer);
    n = _outN.value;
    geracao = _outGer.value;
    return r;
  }

  int get geracaoAtual => _geracao(_m);
  int get ponteiro => _outDados.value.address;

  /// Visão (sem cópia no lado Dart) sobre a memória do Rust: `n * stride` floats.
  Float32List vista() {
    if (n == 0) return Float32List(0);
    return _outDados.value.asTypedList(n * stride);
  }

  /// Duração interna no Rust: 0 = avancar, 1 = obter (empacotar), em ns.
  int tempoNs(int qual) => _tempo(_m, qual);

  void liberar() {
    _liberar(_m);
    calloc.free(_outDados);
    calloc.free(_outN);
    calloc.free(_outGer);
  }
}
