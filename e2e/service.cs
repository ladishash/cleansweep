// A service that does nothing, for the admin test.
using System.ServiceProcess;
class ZorbexService : ServiceBase {
    static void Main() { Run(new ZorbexService { ServiceName = "ZorbexAdminSvc", CanStop = true }); }
}
