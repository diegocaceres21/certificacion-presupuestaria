use sqlx::SqlitePool;
use tauri::State;

use crate::auth;
use crate::models::*;

/// Opens a native Save-As dialog and writes the provided bytes to the chosen path.
/// `data` is a base64-encoded string of the file content.
/// Returns `true` if the file was saved, `false` if the user cancelled.
#[tauri::command]
pub async fn save_file(filename: String, data: String) -> Result<bool, String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let bytes = STANDARD
        .decode(&data)
        .map_err(|e| format!("Error decodificando base64: {}", e))?;

    let path = tokio::task::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_file_name(&filename)
            .save_file()
    })
    .await
    .map_err(|e| format!("Error abriendo diálogo: {}", e))?;

    match path {
        Some(p) => {
            std::fs::write(&p, &bytes)
                .map_err(|e| format!("Error al guardar el archivo: {}", e))?;
            Ok(true)
        }
        None => Ok(false),
    }
}

#[tauri::command]
pub async fn obtener_reporte(
    pool: State<'_, SqlitePool>,
    token: String,
    filtros: Option<FiltrosReporte>,
) -> Result<ReporteCompleto, String> {
    let _claims = auth::validate_token(&token)
        .map_err(|e| format!("Token inválido: {}", e))?;

    let filtros = filtros.unwrap_or_default();
    let where_clause = build_date_filter(&filtros);

    // Summary
    let resumen_query = format!(
        "SELECT COUNT(*) as total_certificaciones, CAST(SUM(c.monto_total) AS TEXT) as monto_total
         FROM certificacion c WHERE c.deleted_at IS NULL {}",
        where_clause
    );
    let resumen = sqlx::query_as::<_, ReporteResumen>(&resumen_query)
        .fetch_one(pool.inner())
        .await
        .map_err(|e| format!("Error obteniendo resumen: {}", e))?;

    // By unit
    let por_unidad_query = format!(
        "SELECT uo.id as unidad_id, uo.codigo as unidad_codigo, uo.unidad as unidad_nombre,
                COUNT(*) as total_certificaciones, CAST(SUM(c.monto_total) AS TEXT) as monto_total
         FROM certificacion c
         INNER JOIN unidad_organizacional uo ON c.id_unidad = uo.id
         WHERE c.deleted_at IS NULL {}
         GROUP BY uo.id, uo.codigo, uo.unidad
         ORDER BY CAST(SUM(c.monto_total) AS REAL) DESC",
        where_clause
    );
    let por_unidad = sqlx::query_as::<_, ReportePorUnidad>(&por_unidad_query)
        .fetch_all(pool.inner())
        .await
        .map_err(|e| format!("Error obteniendo reporte por unidad: {}", e))?;

    // By account
    let por_cuenta_query = format!(
        "SELECT cc.id as cuenta_id, cc.codigo as cuenta_codigo, cc.cuenta as cuenta_nombre, cc.nivel,
                COUNT(*) as total_certificaciones, CAST(SUM(d.monto) AS TEXT) as monto_total
         FROM certificacion_cuenta_detalle d
         INNER JOIN certificacion c ON d.id_certificacion = c.id
         INNER JOIN cuenta_contable cc ON d.id_cuenta_contable = cc.id
         WHERE c.deleted_at IS NULL {}
         GROUP BY cc.id, cc.codigo, cc.cuenta, cc.nivel
         ORDER BY cc.codigo",
        where_clause
    );
    let por_cuenta = sqlx::query_as::<_, ReportePorCuenta>(&por_cuenta_query)
        .fetch_all(pool.inner())
        .await
        .map_err(|e| format!("Error obteniendo reporte por cuenta: {}", e))?;

    // By project
    let por_proyecto_query = format!(
        "SELECT p.nombre as proyecto_nombre,
                COUNT(*) as total_certificaciones, CAST(SUM(c.monto_total) AS TEXT) as monto_total
         FROM certificacion c
         INNER JOIN proyecto p ON c.id_proyecto = p.id
         WHERE c.deleted_at IS NULL AND c.id_proyecto IS NOT NULL {}
         GROUP BY p.id, p.nombre
         ORDER BY CAST(SUM(c.monto_total) AS REAL) DESC",
        where_clause
    );
    let por_proyecto = sqlx::query_as::<_, ReportePorProyecto>(&por_proyecto_query)
        .fetch_all(pool.inner())
        .await
        .map_err(|e| format!("Error obteniendo reporte por proyecto: {}", e))?;

    // Hierarchical account report: all accounts + cert counts for leaves (nivel 5)
    let por_cuenta_jerarquico_query = format!(
         "SELECT cc.id as cuenta_id, cc.codigo as cuenta_codigo, cc.cuenta as cuenta_nombre,
              cc.nivel, cc.id_cuenta_padre,
              COALESCE(agg.total_certificaciones, 0) as total_certificaciones,
              agg.monto_total
          FROM cuenta_contable cc
          LEFT JOIN (
            SELECT d.id_cuenta_contable,
                COUNT(*) as total_certificaciones,
                CAST(SUM(d.monto) AS TEXT) as monto_total
            FROM certificacion_cuenta_detalle d
            INNER JOIN certificacion c ON d.id_certificacion = c.id
            WHERE c.deleted_at IS NULL {}
            GROUP BY d.id_cuenta_contable
          ) agg ON agg.id_cuenta_contable = cc.id
          WHERE cc.activo = 1
          ORDER BY cc.codigo",
         where_clause
        );
    let por_cuenta_jerarquico = sqlx::query_as::<_, ReporteCuentaJerarquico>(&por_cuenta_jerarquico_query)
        .fetch_all(pool.inner())
        .await
        .map_err(|e| format!("Error obteniendo reporte jerárquico: {}", e))?;

    Ok(ReporteCompleto {
        resumen,
        por_unidad,
        por_cuenta,
        por_proyecto,
        por_cuenta_jerarquico,
    })
}

fn build_date_filter(filtros: &FiltrosReporte) -> String {
    let mut conditions = Vec::new();

    if let Some(ref fecha_desde) = filtros.fecha_desde {
        conditions.push(format!("AND c.fecha_certificacion >= '{}'", fecha_desde));
    }
    if let Some(ref fecha_hasta) = filtros.fecha_hasta {
        conditions.push(format!("AND c.fecha_certificacion <= '{}'", fecha_hasta));
    }
    if let Some(mes) = filtros.mes {
        conditions.push(format!("AND CAST(strftime('%m', c.fecha_certificacion) AS INTEGER) = {}", mes));
    }
    if let Some(anio) = filtros.anio {
        conditions.push(format!("AND CAST(strftime('%Y', c.fecha_certificacion) AS INTEGER) = {}", anio));
    }

    conditions.join(" ")
}

/// Returns the breakdown of a single unidad: monto per cuenta contable.
#[tauri::command]
pub async fn reporte_detalle_unidad(
    pool: State<'_, SqlitePool>,
    token: String,
    id_unidad: String,
    filtros: Option<FiltrosReporte>,
) -> Result<Vec<DetalleUnidadPorCuenta>, String> {
    let _claims = auth::validate_token(&token)
        .map_err(|e| format!("Token inválido: {}", e))?;
    let filtros = filtros.unwrap_or_default();
    let where_clause = build_date_filter(&filtros);
    let query = format!(
        "SELECT cc.codigo as cuenta_codigo, cc.cuenta as cuenta_nombre, cc.nivel,
                COUNT(*) as total_certificaciones,
                CAST(SUM(d.monto) AS TEXT) as monto_total
         FROM certificacion_cuenta_detalle d
         INNER JOIN certificacion c ON d.id_certificacion = c.id
         INNER JOIN cuenta_contable cc ON d.id_cuenta_contable = cc.id
         WHERE c.deleted_at IS NULL AND c.id_unidad = ? {}
         GROUP BY cc.id, cc.codigo, cc.cuenta, cc.nivel
         ORDER BY cc.codigo",
        where_clause
    );
    sqlx::query_as::<_, DetalleUnidadPorCuenta>(&query)
        .bind(&id_unidad)
        .fetch_all(pool.inner())
        .await
        .map_err(|e| format!("Error obteniendo detalle unidad: {}", e))
}

/// Returns the breakdown of a single cuenta contable: monto per unidad organizacional.
#[tauri::command]
pub async fn reporte_detalle_cuenta(
    pool: State<'_, SqlitePool>,
    token: String,
    id_cuenta: String,
    filtros: Option<FiltrosReporte>,
) -> Result<Vec<DetalleCuentaPorUnidad>, String> {
    let _claims = auth::validate_token(&token)
        .map_err(|e| format!("Token inválido: {}", e))?;
    let filtros = filtros.unwrap_or_default();
    let where_clause = build_date_filter(&filtros);
    let query = format!(
        "SELECT uo.codigo as unidad_codigo, uo.unidad as unidad_nombre,
                COUNT(*) as total_certificaciones,
                CAST(SUM(d.monto) AS TEXT) as monto_total
         FROM certificacion_cuenta_detalle d
         INNER JOIN certificacion c ON d.id_certificacion = c.id
         INNER JOIN unidad_organizacional uo ON c.id_unidad = uo.id
         WHERE c.deleted_at IS NULL AND d.id_cuenta_contable = ? {}
         GROUP BY uo.id, uo.codigo, uo.unidad
         ORDER BY CAST(SUM(d.monto) AS REAL) DESC",
        where_clause
    );
    sqlx::query_as::<_, DetalleCuentaPorUnidad>(&query)
        .bind(&id_cuenta)
        .fetch_all(pool.inner())
        .await
        .map_err(|e| format!("Error obteniendo detalle cuenta: {}", e))
}

/// Lists certificaciones vigentes (not anuladas) between two dates (inclusive),
/// one row per cuenta contable. Legacy certificaciones without detalle rows
/// fall back to their main cuenta and monto_total.
#[tauri::command]
pub async fn reporte_certificaciones_vigentes(
    pool: State<'_, SqlitePool>,
    token: String,
    fecha_desde: String,
    fecha_hasta: String,
) -> Result<Vec<CertificacionVigenteExport>, String> {
    let _claims = auth::validate_token(&token)
        .map_err(|e| format!("Token inválido: {}", e))?;

    sqlx::query_as::<_, CertificacionVigenteExport>(
        "SELECT c.nro_certificacion, c.anio_certificacion,
                DATE(c.fecha_certificacion) as fecha_certificacion, c.concepto,
                uo.codigo as unidad_codigo, uo.unidad as unidad_nombre,
                cc.codigo as cuenta_codigo, cc.cuenta as cuenta_nombre,
                CAST(COALESCE(d.monto, c.monto_total) AS TEXT) as monto
         FROM certificacion c
         INNER JOIN unidad_organizacional uo ON c.id_unidad = uo.id
         LEFT JOIN certificacion_cuenta_detalle d ON d.id_certificacion = c.id
         INNER JOIN cuenta_contable cc ON cc.id = COALESCE(d.id_cuenta_contable, c.id_cuenta_contable)
         WHERE c.deleted_at IS NULL
           AND DATE(c.fecha_certificacion) >= DATE(?)
           AND DATE(c.fecha_certificacion) <= DATE(?)
         ORDER BY c.fecha_certificacion, c.anio_certificacion, c.nro_certificacion, cc.codigo",
    )
    .bind(fecha_desde)
    .bind(fecha_hasta)
    .fetch_all(pool.inner())
    .await
    .map_err(|e| format!("Error obteniendo certificaciones vigentes: {}", e))
}
