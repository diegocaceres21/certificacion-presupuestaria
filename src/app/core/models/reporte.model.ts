export interface ReporteResumen {
  total_certificaciones: number;
  monto_total: string | null;
}

export interface ReportePorUnidad {
  unidad_id: string;
  unidad_codigo: number;
  unidad_nombre: string;
  total_certificaciones: number;
  monto_total: string | null;
}

export interface ReportePorCuenta {
  cuenta_id: string;
  cuenta_codigo: string;
  cuenta_nombre: string;
  nivel: number;
  total_certificaciones: number;
  monto_total: string | null;
}

export interface ReportePorProyecto {
  proyecto_nombre: string;
  total_certificaciones: number;
  monto_total: string | null;
}

export interface ReporteCuentaJerarquico {
  cuenta_id: string;
  cuenta_codigo: string;
  cuenta_nombre: string;
  nivel: number;
  id_cuenta_padre: string | null;
  total_certificaciones: number;
  monto_total: string | null;
}

export interface ReporteCompleto {
  resumen: ReporteResumen;
  por_unidad: ReportePorUnidad[];
  por_cuenta: ReportePorCuenta[];
  por_proyecto: ReportePorProyecto[];
  por_cuenta_jerarquico: ReporteCuentaJerarquico[];
}

export interface FiltrosReporte {
  fecha_desde?: string;
  fecha_hasta?: string;
  mes?: number;
  anio?: number;
}

export interface DetalleUnidadPorCuenta {
  cuenta_codigo: string;
  cuenta_nombre: string;
  nivel: number;
  total_certificaciones: number;
  monto_total: string | null;
}

export interface DetalleCuentaPorUnidad {
  unidad_codigo: number;
  unidad_nombre: string;
  total_certificaciones: number;
  monto_total: string | null;
}

export interface CertificacionVigenteExport {
  nro_certificacion: number;
  anio_certificacion: number;
  fecha_certificacion: string;
  concepto: string;
  unidad_codigo: number;
  unidad_nombre: string;
  cuenta_codigo: string;
  cuenta_nombre: string;
  monto: string;
}
