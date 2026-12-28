using System;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Security.Cryptography;
using System.Text;
using System.Threading;


internal static class Updater {
    internal static readonly Version Current = new Version("0.7.3");
    static readonly string Profile = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "MonoBrowser");
    static readonly string Inbox = Path.Combine(Profile, "Updates");
    internal const string GitHub="https://github.com/gpdgleb/mono-browser-releases/releases/latest/download/";
    const string Key = "PUBLIC_KEY_XML";
    const int MaxBytes = 64*1024*1024;

    static void Fetch(string source, string file, Stream dest, int limit) {
        if (source.Length == 0) {
            using (var f = File.OpenRead(Path.Combine(Inbox,file))) Copy(f,dest,limit);
            return;
        }
        Uri uri = new Uri(new Uri(source),file);
        if (uri.Scheme != "https" || uri.UserInfo.Length>0) throw new InvalidDataException();
        for(int hop=0;hop<6;hop++) {
        if(uri.Scheme!="https" || uri.UserInfo.Length>0) throw new InvalidDataException();
        if(source==GitHub && (!uri.IsDefaultPort || (uri.Host!="github.com" && uri.Host!="release-assets.githubusercontent.com" && uri.Host!="objects.githubusercontent.com" && uri.Host!="github-releases.githubusercontent.com"))) throw new InvalidDataException();
        var req = (HttpWebRequest)WebRequest.Create(uri);
        req.UserAgent="MonoBrowser/"+Current;
        req.Headers[HttpRequestHeader.CacheControl]="no-cache";
        req.Timeout = 15000;
        req.ReadWriteTimeout = 20000;
        req.AllowAutoRedirect = false;
        using (var res = (HttpWebResponse)req.GetResponse()) {
            if(source==GitHub && ((int)res.StatusCode==301 || (int)res.StatusCode==302 || (int)res.StatusCode==307 || (int)res.StatusCode==308)){
                uri=new Uri(uri,res.Headers["Location"]);
                continue;
            }
            if (res.StatusCode != HttpStatusCode.OK || res.ContentLength>limit) throw new InvalidDataException();
            using (var stream = res.GetResponseStream()) Copy(stream,dest,limit);
            return;
        }
        }
        throw new InvalidDataException();
    }
    static void Copy(Stream input, Stream output, int limit) {
        byte[] buf = new byte[65536];
        int n;
        while ((n=input.Read(buf,0,buf.Length))>0) {
            limit-=n;
            if (limit<0) throw new InvalidDataException();
            output.Write(buf,0,n);
        }
    }
    internal static Version Verify(string manifest, out string hash) {
        string[] fields = manifest.TrimEnd('\r','\n').Split('|');
        if (fields.Length!=3 || fields[1].Length!=64) throw new InvalidDataException();
        using(var rsa=new RSACryptoServiceProvider()) {
            rsa.PersistKeyInCsp=false;
            rsa.FromXmlString(Key);
            byte[] bytes=Encoding.ASCII.GetBytes("Mono-x64|"+fields[0]+"|"+fields[1]);
            if(!rsa.VerifyData(bytes,"SHA256",Convert.FromBase64String(fields[2]))) throw new CryptographicException();
        }
        hash=fields[1];
        var version = new Version(fields[0]);
        if(version.ToString(3)!=fields[0]) throw new InvalidDataException();
        return version;
    }
    internal static void VerifyFile(Stream file, string expected) {
        file.Position=0;
        using(var sha=SHA256.Create()) {
            if(BitConverter.ToString(sha.ComputeHash(file)).Replace("-","")!=expected) throw new CryptographicException();
        }
    }
    static void Status(string text) {
        File.WriteAllText(Path.Combine(Profile,"update-status.txt"),DateTime.Now.ToString("dd.MM HH:mm")+" · "+text,new UTF8Encoding(false));
    }
    static void Check(string source) {
        Directory.CreateDirectory(Inbox);
        string path=Path.Combine(Profile,"Mono-pending-setup.exe");
        if(File.Exists(path)) File.Delete(path);
        if(source=="" && !File.Exists(Path.Combine(Inbox,"latest.txt"))) { Status("Нет локального пакета"); return; }
        string digest;
        Version next;
        using(var m=new MemoryStream()) {
            Fetch(source,"latest.txt",m,4096);
            next=Verify(Encoding.ASCII.GetString(m.ToArray()),out digest);
        }
        if(next<=Current) {Status("Установлена актуальная версия");return;}

        try {
            using(var file=new FileStream(path,FileMode.CreateNew,FileAccess.Write,FileShare.None))
                Fetch(source,"Mono-Setup-"+next+"-x64.exe",file,MaxBytes);
            using(var locked=File.Open(path,FileMode.Open,FileAccess.Read,FileShare.Read)) {
                VerifyFile(locked,digest);
                if(new Version(FileVersionInfo.GetVersionInfo(path).FileVersion).ToString(3)!=next.ToString()) throw new InvalidDataException();

                Status("Запущена установка "+next);
                using(var proc=Process.Start(new ProcessStartInfo(path,"/VERYSILENT /NORESTART /SUPPRESSMSGBOXES /SP-") {
                    UseShellExecute=false, WorkingDirectory=Profile
                })) {
                    // Leave before Setup replaces the updater executable.
                    return;
                }
            }
        } finally {
            try { File.Delete(path); } catch(IOException) {} catch(UnauthorizedAccessException) {}
        }
    }
    static void Main(string[] args) {
        try {
            bool created;
            using(var guard=new Mutex(true,@"Local\MonoBrowserUpdateCheck",out created)) {
                if(!created || args.Length>1) return;
                Directory.CreateDirectory(Profile);
                ServicePointManager.SecurityProtocol=SecurityProtocolType.Tls12;
                Check(args.Length==0?GitHub:args[0]);
            }
        } catch(CryptographicException) {
            try {Status("Подпись или хеш не совпадают");}catch{}
        } catch(Exception) {
            try {Status("Проверка не удалась");}catch{}
        }
    }
}
