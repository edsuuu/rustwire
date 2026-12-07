use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

/// Serves the client files.
pub struct Provider;

impl ServiceProvider for Provider {
    fn register(&self, registrar: &mut Registrar) {
        registrar.routing().assets("rust-wire", laravel::embed!("assets"));
    }
}
