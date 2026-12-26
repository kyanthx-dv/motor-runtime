-- Quem leva um golpe fica em câmera lenta por 1,5 s: só ele, o jogo segue normal.
quando("evento", "arma.acertou", function(e)
	e:ritmo(0.2, 1.5)
	e:piscar(0.3)
end)
