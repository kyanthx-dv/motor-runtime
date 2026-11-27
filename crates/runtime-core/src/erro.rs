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
    OrigemInexistente,
    FormatoInvalido,
    FormatoFuturo,
    SemMigracao,
    EstadoInvalido,
    EntidadeInvalida,
    PaiInexistente,
    PaiCiclo,
    SaveInvalido,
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
            Codigo::OrigemInexistente => "origem_inexistente",
            Codigo::FormatoInvalido => "formato_invalido",
            Codigo::FormatoFuturo => "formato_futuro",
            Codigo::SemMigracao => "sem_migracao",
            Codigo::EstadoInvalido => "estado_invalido",
            Codigo::EntidadeInvalida => "entidade_invalida",
            Codigo::PaiInexistente => "pai_inexistente",
            Codigo::PaiCiclo => "pai_ciclo",
            Codigo::SaveInvalido => "save_invalido",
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
