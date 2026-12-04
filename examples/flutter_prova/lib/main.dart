import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'demo.dart';
import 'medicao.dart';

void main() => runApp(const App());

class App extends StatelessWidget {
  const App({super.key});

  @override
  Widget build(BuildContext context) => MaterialApp(
        title: 'Prova do runtime nativo',
        theme: ThemeData.dark(useMaterial3: true),
        home: const Menu(),
      );
}

class Menu extends StatelessWidget {
  const Menu({super.key});

  @override
  Widget build(BuildContext context) => Scaffold(
        body: SafeArea(
          child: Center(
            child: Column(mainAxisSize: MainAxisSize.min, children: [
              const Text('Prova do runtime nativo (Rust + Flutter, sem WebView)'),
              const SizedBox(height: 16),
              FilledButton(
                onPressed: () => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => const TelaDemo())),
                child: const Text('Demo jogável'),
              ),
              const SizedBox(height: 8),
              OutlinedButton(
                onPressed: () => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => const Tela())),
                child: const Text('Medição completa'),
              ),
            ]),
          ),
        ),
      );
}

class Tela extends StatefulWidget {
  const Tela({super.key});

  @override
  State<Tela> createState() => _TelaState();
}

class _TelaState extends State<Tela> with TickerProviderStateMixin {
  late final Prova prova = Prova(this);
  String status = 'Aparelho frio, sem carregar, brilho fixo, apps fechados. Depois toque em Iniciar.';
  String? relatorio;
  bool rodando = false;
  bool pronto = false;
  bool copiado = false;

  @override
  void initState() {
    super.initState();
    prova.iniciar().then((_) {
      if (mounted) setState(() => pronto = true);
    });
  }

  @override
  void dispose() {
    prova.dispose();
    super.dispose();
  }

  Future<void> _iniciar() async {
    final tela = MediaQuery.of(context).size;
    setState(() {
      rodando = true;
      relatorio = null;
      copiado = false;
    });
    String r;
    try {
      r = await prova.executar((s) {
        if (mounted) setState(() => status = s);
      }, tela);
    } catch (e, st) {
      r = 'ERRO: $e\n$st';
    }
    if (mounted) {
      setState(() {
        rodando = false;
        relatorio = r;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: Stack(
        children: [
          Positioned.fill(child: CustomPaint(painter: Pintor(prova))),
          if (rodando)
            SafeArea(
              child: Container(
                color: const Color(0xAA000000),
                padding: const EdgeInsets.all(8),
                child: Text(status),
              ),
            ),
          if (!rodando)
            Positioned.fill(
              child: Container(
                color: const Color(0xFF101418),
                child: SafeArea(
                  child: Padding(
                    padding: const EdgeInsets.all(12),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(status),
                        const SizedBox(height: 8),
                        Row(children: [
                          FilledButton(
                            onPressed: pronto ? _iniciar : null,
                            child: Text(relatorio == null ? 'Iniciar' : 'Repetir'),
                          ),
                          const SizedBox(width: 12),
                          if (relatorio != null)
                            OutlinedButton(
                              onPressed: () async {
                                await Clipboard.setData(ClipboardData(text: relatorio!));
                                if (mounted) setState(() => copiado = true);
                              },
                              child: Text(copiado ? 'Copiado' : 'Copiar resultado'),
                            ),
                        ]),
                        const SizedBox(height: 8),
                        if (relatorio != null)
                          Expanded(
                            child: SingleChildScrollView(
                              child: SelectableText(
                                relatorio!,
                                style: const TextStyle(fontFamily: 'monospace', fontSize: 11),
                              ),
                            ),
                          ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}
