use serde::Serialize;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("Error de entrada/salida: {0}")]
    Io(#[from] std::io::Error),

    #[error("Error de serialización JSON: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Error en archivo ZIP: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("Error de archivo o descompresión: {0}")]
    Archive(String),

    #[error("El juego '{0}' está actualmente en ejecución. Cierra el juego antes de modificar mods o restaurar archivos.")]
    GameRunning(String),

    #[error("Elemento no encontrado: {0}")]
    NotFound(String),

    #[error("Operación no permitida: {0}")]
    OperationDenied(String),

    #[error("Error interno: {0}")]
    Custom(String),
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}
