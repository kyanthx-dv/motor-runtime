use std::fmt;

/// Código estável de erro. É o que os vetores comparam; a mensagem em texto pode mudar à vontade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codigo {
    CreateDadosInvalidos,
    IdInvalido,
    IdDuplicado,
    NomeInvalido,
    TransformInvalido,
    VelocityInvalido,
    AttrInvalido,
    EtiquetasInvalido,
    PaiInvalido,
    ModeloInvalido,
    SpriteInvalido,
    OrigemInexistente,
    FormatoInvalido,
    FormatoFuturo,
    SemMigracao,
    EstadoInvalido,
    EntidadeInvalida,
    PaiInexistente,
    PaiCiclo,
    SaveInvalido,
    VariavelNomeInvalido,
    VariavelJaDeclarada,
    VariavelValorInvalido,
    VariavelInexistente,
    VariavelTipoIncompativel,
    VariavelNaoNumerica,
    ListaNomeInvalido,
    ListaLimite,
    ListaItemInvalido,
    ListaCheia,
    ListaPosicaoInvalida,
    VarsInvalido,
    ListasInvalido,
    TileForaDaPaleta,
    AnimacaoQuadrosInvalido,
    AnimacaoFpsInvalido,
    PassoDtInvalido,
    TempoSegundosInvalido,
    TempoLimite,
    TweenCampoInvalido,
    TweenValorInvalido,
    TweenDuracaoInvalida,
    TweenCurvaInvalida,
    TweenLimite,
    LoteInvalido,
    ComandoInvalido,
    ComandoDesconhecido,
}

impl Codigo {
    pub fn como_str(self) -> &'static str {
        match self {
            Codigo::CreateDadosInvalidos => "create_dados_invalidos",
            Codigo::IdInvalido => "id_invalido",
            Codigo::IdDuplicado => "id_duplicado",
            Codigo::NomeInvalido => "nome_invalido",
            Codigo::TransformInvalido => "transform_invalido",
            Codigo::VelocityInvalido => "velocity_invalido",
            Codigo::AttrInvalido => "attr_invalido",
            Codigo::EtiquetasInvalido => "etiquetas_invalido",
            Codigo::PaiInvalido => "pai_invalido",
            Codigo::ModeloInvalido => "modelo_invalido",
            Codigo::SpriteInvalido => "sprite_invalido",
            Codigo::OrigemInexistente => "origem_inexistente",
            Codigo::FormatoInvalido => "formato_invalido",
            Codigo::FormatoFuturo => "formato_futuro",
            Codigo::SemMigracao => "sem_migracao",
            Codigo::EstadoInvalido => "estado_invalido",
            Codigo::EntidadeInvalida => "entidade_invalida",
            Codigo::PaiInexistente => "pai_inexistente",
            Codigo::PaiCiclo => "pai_ciclo",
            Codigo::SaveInvalido => "save_invalido",
            Codigo::VariavelNomeInvalido => "variavel_nome_invalido",
            Codigo::VariavelJaDeclarada => "variavel_ja_declarada",
            Codigo::VariavelValorInvalido => "variavel_valor_invalido",
            Codigo::VariavelInexistente => "variavel_inexistente",
            Codigo::VariavelTipoIncompativel => "variavel_tipo_incompativel",
            Codigo::VariavelNaoNumerica => "variavel_nao_numerica",
            Codigo::ListaNomeInvalido => "lista_nome_invalido",
            Codigo::ListaLimite => "lista_limite",
            Codigo::ListaItemInvalido => "lista_item_invalido",
            Codigo::ListaCheia => "lista_cheia",
            Codigo::ListaPosicaoInvalida => "lista_posicao_invalida",
            Codigo::VarsInvalido => "vars_invalido",
            Codigo::ListasInvalido => "listas_invalido",
            Codigo::TileForaDaPaleta => "tile_fora_da_paleta",
            Codigo::AnimacaoQuadrosInvalido => "animacao_quadros_invalido",
            Codigo::AnimacaoFpsInvalido => "animacao_fps_invalido",
            Codigo::PassoDtInvalido => "passo_dt_invalido",
            Codigo::TempoSegundosInvalido => "tempo_segundos_invalido",
            Codigo::TempoLimite => "tempo_limite",
            Codigo::TweenCampoInvalido => "tween_campo_invalido",
            Codigo::TweenValorInvalido => "tween_valor_invalido",
            Codigo::TweenDuracaoInvalida => "tween_duracao_invalida",
            Codigo::TweenCurvaInvalida => "tween_curva_invalida",
            Codigo::TweenLimite => "tween_limite",
            Codigo::LoteInvalido => "lote_invalido",
            Codigo::ComandoInvalido => "comando_invalido",
            Codigo::ComandoDesconhecido => "comando_desconhecido",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Erro {
    pub codigo: Codigo,
    pub detalhe: String,
}

impl Erro {
    pub fn novo(codigo: Codigo, detalhe: impl Into<String>) -> Self {
        Erro {
            codigo,
            detalhe: detalhe.into(),
        }
    }
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.codigo.como_str(), self.detalhe)
    }
}

impl std::error::Error for Erro {}
