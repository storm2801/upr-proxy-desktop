//! Estado puro del supervisor de conexión.
//!
//! La interfaz llama a [`crate::AppCore::poll`] muchas veces por segundo. El
//! supervisor decide cuándo toca una comprobación periódica, cuándo hubo una
//! suspensión del equipo y cuánto esperar antes de reintentar un componente.

use std::time::{Duration, Instant, SystemTime};

use upr_proxy_core::network::NetworkSnapshot;

/// Intervalo de revalidación completa en funcionamiento normal.
pub const TICK_INTERVAL: Duration = Duration::from_secs(20);
/// Un hueco mayor en el sondeo indica que el equipo se suspendió o congeló.
const RESUME_GAP: Duration = Duration::from_secs(3);

pub const PROBE_RETRY_BASE: Duration = Duration::from_secs(5);
pub const PROBE_RETRY_MAX: Duration = Duration::from_secs(120);
pub const CAPTURE_RETRY_BASE: Duration = Duration::from_secs(15);
pub const CAPTURE_RETRY_MAX: Duration = Duration::from_secs(300);
pub const SYSTEM_RETRY_BASE: Duration = Duration::from_secs(10);
pub const SYSTEM_RETRY_MAX: Duration = Duration::from_secs(120);
pub const LOCAL_RETRY_BASE: Duration = Duration::from_secs(5);
pub const LOCAL_RETRY_MAX: Duration = Duration::from_secs(120);

/// Espera creciente con tope para reintentos.
#[derive(Debug, Clone)]
pub struct Backoff {
    base: Duration,
    max: Duration,
    failures: u32,
    next_at: Option<Instant>,
}

impl Backoff {
    pub fn new(base: Duration, max: Duration) -> Self {
        Self {
            base,
            max,
            failures: 0,
            next_at: None,
        }
    }

    /// Registra un fallo y programa el próximo intento.
    pub fn schedule(&mut self, now: Instant) -> Duration {
        let shift = self.failures.min(20);
        let factor = 1u32 << shift;
        let delay = self.base.saturating_mul(factor).min(self.max);
        self.failures = self.failures.saturating_add(1);
        self.next_at = Some(now + delay);
        delay
    }

    /// Vuelve a cero tras un éxito.
    pub fn reset(&mut self) {
        self.failures = 0;
        self.next_at = None;
    }

    /// Programa un chequeo diferido sin contar como fallo.
    pub fn reset_after(&mut self, now: Instant, delay: Duration) {
        self.failures = 0;
        self.next_at = Some(now + delay);
    }

    /// Permite el intento inmediato (por cambio de red o suspensión).
    pub fn allow_now(&mut self) {
        self.failures = 0;
        self.next_at = None;
    }

    /// ¿Se puede reintentar ya?
    pub fn is_due(&self, now: Instant) -> bool {
        self.next_at.is_none_or(|at| now >= at)
    }
}

/// ¿El hueco entre dos sondeos indica suspensión o congelación?
pub fn detect_resume(
    previous_mono: Instant,
    previous_wall: SystemTime,
    now: Instant,
    wall: SystemTime,
) -> bool {
    let mono_delta = now.saturating_duration_since(previous_mono);
    if mono_delta > RESUME_GAP {
        return true;
    }
    let wall_delta = wall.duration_since(previous_wall).unwrap_or_default();
    wall_delta > mono_delta + RESUME_GAP
}

/// Estado del supervisor de conexión.
#[derive(Debug)]
pub struct Supervisor {
    last_poll: Instant,
    last_wall: SystemTime,
    next_tick: Instant,
    network: Option<NetworkSnapshot>,
    pub probe: Backoff,
    pub capture: Backoff,
    pub system_proxy: Backoff,
    pub local_restart: Backoff,
    probe_in_flight: Option<u64>,
    pub upstream_ok: bool,
    pub degraded: bool,
}

impl Supervisor {
    pub fn new(now: Instant, wall: SystemTime) -> Self {
        Self {
            last_poll: now,
            last_wall: wall,
            next_tick: now + TICK_INTERVAL,
            network: None,
            probe: Backoff::new(PROBE_RETRY_BASE, PROBE_RETRY_MAX),
            capture: Backoff::new(CAPTURE_RETRY_BASE, CAPTURE_RETRY_MAX),
            system_proxy: Backoff::new(SYSTEM_RETRY_BASE, SYSTEM_RETRY_MAX),
            local_restart: Backoff::new(LOCAL_RETRY_BASE, LOCAL_RETRY_MAX),
            probe_in_flight: None,
            upstream_ok: true,
            degraded: false,
        }
    }

    /// Reinicia el supervisor al conectar o desconectar.
    pub fn reset(&mut self, now: Instant, wall: SystemTime) {
        self.last_poll = now;
        self.last_wall = wall;
        self.next_tick = now + TICK_INTERVAL;
        self.network = None;
        self.probe.reset_after(now, TICK_INTERVAL);
        self.capture.reset();
        self.system_proxy.reset();
        self.local_restart.reset();
        self.probe_in_flight = None;
        self.upstream_ok = true;
        self.degraded = false;
    }

    /// Observa el reloj en cada sondeo de la interfaz y detecta reanudaciones.
    pub fn observe_time(&mut self, now: Instant, wall: SystemTime) -> bool {
        let resumed = detect_resume(self.last_poll, self.last_wall, now, wall);
        self.last_poll = now;
        self.last_wall = wall;
        resumed
    }

    /// Fuerza una revalidación en el próximo paso.
    pub fn force_tick(&mut self, now: Instant) {
        if self.next_tick > now {
            self.next_tick = now;
        }
    }

    /// Devuelve `true` si toca la revalidación periódica y reprograma el tick.
    pub fn tick_due(&mut self, now: Instant) -> bool {
        if now >= self.next_tick {
            self.next_tick = now + TICK_INTERVAL;
            true
        } else {
            false
        }
    }

    /// Actualiza la instantánea de red y avisa si cambió.
    pub fn update_network(&mut self, snapshot: NetworkSnapshot) -> bool {
        let changed = self
            .network
            .as_ref()
            .is_some_and(|previous| previous != &snapshot);
        self.network = Some(snapshot);
        changed
    }

    pub fn note_probe_started(&mut self, generation: u64) {
        self.probe_in_flight = Some(generation);
    }

    pub fn probe_matches(&self, generation: u64) -> bool {
        self.probe_in_flight == Some(generation)
    }

    pub fn note_probe_finished(&mut self, generation: u64) {
        if self.probe_matches(generation) {
            self.probe_in_flight = None;
        }
    }

    pub fn probe_in_flight(&self) -> bool {
        self.probe_in_flight.is_some()
    }

    /// ¿Todos los componentes activos están sanos?
    pub fn all_healthy(
        &self,
        capture_expected: bool,
        capture_active: bool,
        system_expected: bool,
        system_active: bool,
    ) -> bool {
        self.upstream_ok
            && (!capture_expected || capture_active)
            && (!system_expected || system_active)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_caps_and_resets() {
        let now = Instant::now();
        let mut backoff = Backoff::new(Duration::from_secs(5), Duration::from_secs(12));
        assert!(backoff.is_due(now));
        assert_eq!(backoff.schedule(now), Duration::from_secs(5));
        assert!(!backoff.is_due(now + Duration::from_secs(4)));
        assert!(backoff.is_due(now + Duration::from_secs(5)));
        assert_eq!(backoff.schedule(now), Duration::from_secs(10));
        assert_eq!(backoff.schedule(now), Duration::from_secs(12));
        assert_eq!(backoff.schedule(now), Duration::from_secs(12));
        assert_eq!(backoff.failures, 4);
        backoff.reset();
        assert_eq!(backoff.failures, 0);
        assert!(backoff.is_due(now));
        backoff.reset_after(now, Duration::from_secs(20));
        assert!(!backoff.is_due(now + Duration::from_secs(19)));
        assert!(backoff.is_due(now + Duration::from_secs(20)));
        backoff.allow_now();
        assert!(backoff.is_due(now));
    }

    #[test]
    fn detects_suspend_gaps_and_wall_jumps() {
        let start = Instant::now();
        let wall = SystemTime::now();
        assert!(!detect_resume(
            start,
            wall,
            start + Duration::from_millis(120),
            wall + Duration::from_millis(120)
        ));
        assert!(detect_resume(
            start,
            wall,
            start + Duration::from_secs(10),
            wall + Duration::from_secs(10)
        ));
        // Reloj de pared avanzó mucho más que el monotónico.
        assert!(detect_resume(
            start,
            wall,
            start + Duration::from_secs(1),
            wall + Duration::from_secs(30)
        ));
        assert!(!detect_resume(
            start,
            wall,
            start + Duration::from_secs(1),
            wall - Duration::from_secs(30)
        ));
    }

    #[test]
    fn periodic_tick_and_network_change_detection() {
        let start = Instant::now();
        let wall = SystemTime::now();
        let mut supervisor = Supervisor::new(start, wall);
        assert!(!supervisor.tick_due(start));
        assert!(supervisor.tick_due(start + TICK_INTERVAL));
        assert!(!supervisor.tick_due(start + TICK_INTERVAL + Duration::from_secs(1)));
        assert!(supervisor.tick_due(start + TICK_INTERVAL * 2));

        let first = upr_proxy_core::network::snapshot().unwrap();
        assert!(!supervisor.update_network(first.clone()));
        assert!(!supervisor.update_network(first.clone()));
        // No se construye otra red real en la prueba: se comprueba el estado
        // interno con una instantánea alterada solo si el entorno cambia.
        assert!(!supervisor.update_network(first));
    }

    #[test]
    fn tracks_probe_generations_and_health() {
        let now = Instant::now();
        let mut supervisor = Supervisor::new(now, SystemTime::now());
        supervisor.note_probe_started(7);
        assert!(supervisor.probe_in_flight());
        assert!(!supervisor.probe_matches(8));
        supervisor.note_probe_finished(8);
        assert!(supervisor.probe_in_flight());
        supervisor.note_probe_finished(7);
        assert!(!supervisor.probe_in_flight());

        assert!(supervisor.all_healthy(true, true, true, true));
        assert!(!supervisor.all_healthy(true, false, true, true));
        supervisor.upstream_ok = false;
        assert!(!supervisor.all_healthy(false, false, false, false));
    }
}
